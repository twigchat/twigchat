use super::{Command, Instant, Line, Packet, ReadError, VERIFY_TIMEOUT, mpsc};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Rooms(BTreeMap<String, Room>);
#[derive(Default)]
struct Room {
    id: Option<String>,
    verify_by: Option<Instant>,
    listeners: BTreeMap<u64, mpsc::Sender<Packet>>,
}
impl Room {
    fn publish(&mut self, packet: impl Fn() -> Packet) {
        self.listeners
            .retain(|_, sender| sender.try_send(packet()).is_ok());
    }
}
impl Rooms {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn command(&mut self, command: Command) -> Option<String> {
        match command {
            Command::Open { login, id, sender } => {
                let room = self.0.entry(login).or_default();
                if let Some(room_id) = &room.id {
                    let _ = sender.try_send(Packet::Verified(room_id.clone()));
                }
                room.listeners.insert(id, sender);
            }
            Command::Close { login, id } => {
                if let Some(room) = self.0.get_mut(&login) {
                    room.listeners.remove(&id);
                    if room.listeners.is_empty() {
                        let joined = room.verify_by.is_some();
                        self.0.remove(&login);
                        return joined.then_some(login);
                    }
                }
            }
        }
        None
    }
    pub(super) fn next_join(&self) -> Option<String> {
        self.0
            .iter()
            .find(|(_, room)| room.verify_by.is_none())
            .map(|(login, _)| login.clone())
    }
    pub(super) fn joined(&mut self, login: &str) {
        if let Some(room) = self.0.get_mut(login) {
            room.verify_by = Some(Instant::now() + VERIFY_TIMEOUT);
        }
    }
    pub(super) fn verify_by(&self) -> Option<Instant> {
        self.0
            .values()
            .filter(|room| room.id.is_none())
            .filter_map(|room| room.verify_by)
            .min()
    }
    fn fail(&mut self, login: &str, reason: ReadError) {
        if let Some(mut room) = self.0.remove(login) {
            room.publish(|| Packet::Failed(reason));
        }
    }
    pub(super) fn fail_all(&mut self, reason: ReadError) {
        for (_, mut room) in std::mem::take(&mut self.0) {
            room.publish(|| Packet::Failed(reason));
        }
    }
    pub(super) fn expire(&mut self) -> Vec<String> {
        let expired: Vec<_> = self
            .0
            .iter()
            .filter(|(_, room)| {
                room.id.is_none() && room.verify_by.is_some_and(|at| at <= Instant::now())
            })
            .map(|(login, _)| login.clone())
            .collect();
        for login in &expired {
            self.fail(login, ReadError::Unverified);
        }
        expired
    }
    pub(super) fn line(&mut self, line: Line<'_>) -> Vec<String> {
        if line.command == "NOTICE" && line.target() == "*" && line.denies("*") {
            let logins = self.0.keys().cloned().collect();
            self.fail_all(ReadError::Denied);
            return logins;
        }
        let Some(login) = line.target().strip_prefix('#') else {
            return Vec::new();
        };
        let Some(room) = self.0.get_mut(login) else {
            return Vec::new();
        };
        let failure = if line.command == "NOTICE" && line.denies(line.target()) {
            Some(ReadError::Denied)
        } else if line.command == "ROOMSTATE" && room.verify_by.is_some() {
            match line
                .tag("room-id")
                .filter(|id| id.bytes().all(|b| b.is_ascii_digit()))
            {
                Some(id) if room.id.as_deref().is_none_or(|known| known == id) => {
                    if room.id.is_none() {
                        room.id = Some(id.into());
                        room.publish(|| Packet::Verified(id.into()));
                    }
                    None
                }
                _ => Some(ReadError::Unverified),
            }
        } else {
            if let Some(id) = &room.id
                && let Some(update) = line.chat_update(id)
            {
                room.publish(|| Packet::Update(update.clone()));
            }
            None
        };
        if let Some(reason) = failure {
            self.fail(login, reason);
            return vec![login.into()];
        }
        Vec::new()
    }
}
