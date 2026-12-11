mod rooms;

use crate::chat::ChatUpdate;
use crate::chat::irc::Line;
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use rooms::Rooms;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until, timeout_at};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite};
use tungstenite::Message;

pub(super) const TWITCH_IRC: &str = "wss://irc-ws.chat.twitch.tv:443";
const VERIFY_TIMEOUT: Duration = Duration::from_secs(15);
const IDLE_TIMEOUT: Duration = Duration::from_secs(7 * 60);
const JOIN_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::chat) enum ReadError {
    Disconnected,
    Unverified,
    Denied,
}

enum Packet {
    Verified(String),
    Update(ChatUpdate),
    Failed(ReadError),
}
enum Command {
    Open {
        login: String,
        id: u64,
        sender: mpsc::Sender<Packet>,
    },
    Close {
        login: String,
        id: u64,
    },
}
struct Registration {
    commands: mpsc::UnboundedSender<Command>,
    login: String,
    id: u64,
}

type ConnectionSlot = Arc<Mutex<Option<mpsc::UnboundedSender<Command>>>>;

struct ConnectionOwner {
    slot: ConnectionSlot,
    sender: mpsc::UnboundedSender<Command>,
}

impl ConnectionOwner {
    fn wanted(&self, rooms: &mut Rooms, commands: &mut mpsc::UnboundedReceiver<Command>) -> bool {
        if !rooms.is_empty() {
            return true;
        }
        // Registering a new room takes this same lock. Drain its Open before
        // retiring an empty socket, so a rapid switch cannot lose that reader.
        let mut slot = self.slot.lock().expect("shared IRC connection");
        while let Ok(command) = commands.try_recv() {
            rooms.command(command);
        }
        if !rooms.is_empty() {
            return true;
        }
        if slot
            .as_ref()
            .is_some_and(|sender| sender.same_channel(&self.sender))
        {
            *slot = None;
        }
        false
    }
}

impl Drop for ConnectionOwner {
    fn drop(&mut self) {
        let mut slot = self.slot.lock().expect("shared IRC connection");
        if slot
            .as_ref()
            .is_some_and(|sender| sender.same_channel(&self.sender))
        {
            *slot = None;
        }
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Close {
            login: self.login.clone(),
            id: self.id,
        });
    }
}
#[derive(Default)]
struct Schedule {
    connect: Option<Instant>,
    join: Option<Instant>,
}

async fn connect_guest(
    endpoint: &str,
) -> Result<WebSocketStream<MaybeTlsStream<TcpStream>>, tungstenite::Error> {
    let (mut socket, _) = connect_async(endpoint).await?;
    let guest = rand::thread_rng().gen_range(1000..100000);
    for command in [
        "CAP REQ :twitch.tv/tags twitch.tv/commands".to_owned(),
        "PASS SCHMOOPIIE".to_owned(),
        format!("NICK justinfan{guest}"),
    ] {
        socket.send(Message::text(command)).await?;
    }
    Ok(socket)
}

// Every listener registers a room on one actor-owned socket. Callers retain
// membership/identity checks and reconnect policy, without owning sockets.
pub(super) struct GuestIrc {
    endpoint: String,
    commands: ConnectionSlot,
    next_id: AtomicU64,
    schedule: Arc<Mutex<Schedule>>,
}
impl GuestIrc {
    pub(super) fn new(endpoint: &str) -> Self {
        Self {
            endpoint: endpoint.into(),
            commands: Arc::default(),
            next_id: AtomicU64::new(0),
            schedule: Arc::default(),
        }
    }
    pub(super) async fn listen<F: Future<Output = bool>>(
        &self,
        login: &str,
        on_verified: impl FnOnce(String) -> F,
        mut on_update: impl FnMut(ChatUpdate) -> bool,
    ) -> Result<(), ReadError> {
        let (sender, mut updates) = mpsc::channel(1024);
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let registration = {
            let mut active = self.commands.lock().expect("shared IRC connection");
            if active.as_ref().is_none_or(|sender| sender.is_closed()) {
                let (sender, receiver) = mpsc::unbounded_channel();
                *active = Some(sender.clone());
                tokio::spawn(run(
                    self.endpoint.clone(),
                    self.schedule.clone(),
                    receiver,
                    ConnectionOwner {
                        slot: self.commands.clone(),
                        sender,
                    },
                ));
            }
            let commands = active.as_ref().expect("IRC actor").clone();
            commands
                .send(Command::Open {
                    login: login.into(),
                    id,
                    sender,
                })
                .map_err(|_| ReadError::Disconnected)?;
            Registration {
                commands,
                login: login.into(),
                id,
            }
        };
        let _registration = registration;
        let mut verify = Some(on_verified);
        while let Some(packet) = updates.recv().await {
            match packet {
                Packet::Verified(id) => {
                    if let Some(confirm) = verify.take()
                        && !confirm(id).await
                    {
                        return Err(ReadError::Unverified);
                    }
                }
                Packet::Update(update) if verify.is_none() => {
                    if !on_update(update) {
                        return Ok(());
                    }
                }
                Packet::Update(_) => {}
                Packet::Failed(reason) => return Err(reason),
            }
        }
        Err(ReadError::Disconnected)
    }
}

async fn run(
    endpoint: String,
    schedule: Arc<Mutex<Schedule>>,
    mut commands: mpsc::UnboundedReceiver<Command>,
    owner: ConnectionOwner,
) {
    let mut rooms = Rooms::default();
    let Some(first) = commands.recv().await else {
        return;
    };
    rooms.command(first);
    let connect_at = {
        let mut schedule = schedule.lock().expect("IRC pacing");
        let at = schedule
            .connect
            .unwrap_or_else(Instant::now)
            .max(Instant::now());
        schedule.connect = Some(at + JOIN_INTERVAL);
        at
    };
    let connecting = async {
        sleep_until(connect_at).await;
        timeout_at(Instant::now() + VERIFY_TIMEOUT, connect_guest(&endpoint)).await
    };
    tokio::pin!(connecting);
    let socket = loop {
        if !owner.wanted(&mut rooms, &mut commands) {
            return;
        }
        tokio::select! {
            biased;
            command = commands.recv() => match command { Some(command) => { rooms.command(command); }, None => return },
            result = &mut connecting => break result,
        }
    };
    let result = match socket {
        Ok(Ok(socket)) => receive(socket, &mut rooms, &schedule, &mut commands, &owner).await,
        _ => Err(ReadError::Disconnected),
    };
    if let Err(reason) = result {
        rooms.fail_all(reason);
    }
}

async fn receive(
    mut socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    rooms: &mut Rooms,
    schedule: &Mutex<Schedule>,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    owner: &ConnectionOwner,
) -> Result<(), ReadError> {
    let welcome_by = Instant::now() + VERIFY_TIMEOUT;
    let mut idle_by = Instant::now() + IDLE_TIMEOUT;
    let mut welcomed = false;
    loop {
        if !owner.wanted(rooms, commands) {
            return Ok(());
        }
        let join_at = welcomed.then(|| rooms.next_join()).flatten().map(|_| {
            schedule
                .lock()
                .expect("IRC pacing")
                .join
                .unwrap_or_else(Instant::now)
        });
        let verify_by = rooms.verify_by();
        tokio::select! {
            biased;
            command = commands.recv() => {
                let Some(command) = command else { return Ok(()) };
                if let Some(login) = rooms.command(command) {
                    socket.send(Message::text(format!("PART #{login}"))).await.map_err(|_| ReadError::Disconnected)?;
                }
            }
            _ = sleep_until(join_at.unwrap_or(idle_by)), if join_at.is_some() => {
                if let Some(login) = rooms.next_join() {
                    socket.send(Message::text(format!("JOIN #{login}"))).await.map_err(|_| ReadError::Disconnected)?;
                    rooms.joined(&login);
                    schedule.lock().expect("IRC pacing").join = Some(Instant::now() + JOIN_INTERVAL);
                }
            }
            _ = sleep_until(verify_by.unwrap_or(idle_by)), if verify_by.is_some() => {
                for login in rooms.expire() {
                    socket.send(Message::text(format!("PART #{login}"))).await.map_err(|_| ReadError::Disconnected)?;
                }
            }
            _ = sleep_until(if welcomed { idle_by } else { welcome_by }) => return Err(ReadError::Disconnected),
            frame = socket.next() => {
                idle_by = Instant::now() + IDLE_TIMEOUT;
                let frame = frame.ok_or(ReadError::Disconnected)?.map_err(|_| ReadError::Disconnected)?;
                let text = match frame { Message::Text(text) => text, Message::Close(_) => return Err(ReadError::Disconnected), _ => continue };
                for line in text.lines().filter_map(Line::parse) {
                    match line.command {
                        "PING" => socket.send(Message::text(format!("PONG {}", line.params))).await.map_err(|_| ReadError::Disconnected)?,
                        "001" => welcomed = true,
                        "RECONNECT" => return Err(ReadError::Disconnected),
                        _ => for login in rooms.line(line) {
                            socket.send(Message::text(format!("PART #{login}"))).await.map_err(|_| ReadError::Disconnected)?;
                        },
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
