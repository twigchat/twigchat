use super::{
    Data, DirectFeed, Failure, Reader, Room,
    protocol::{MessageEvent, RecentMessages, deliver_message},
};
use chrono::{DateTime, FixedOffset, Utc};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, sleep_until},
};

const FOREGROUND_INTERVAL: Duration = Duration::from_secs(4);
const BACKGROUND_INTERVAL: Duration = Duration::from_secs(30);
const REQUEST_WINDOW: Duration = Duration::from_secs(60);
const REQUESTS_PER_WINDOW: usize = 30;
const BACKGROUND_REQUESTS_PER_WINDOW: usize = 12;

#[derive(Default)]
pub(super) struct RequestBudget {
    requests: VecDeque<(Instant, bool)>,
    rooms: HashMap<u64, Instant>,
}

impl RequestBudget {
    fn claim(&mut self, now: Instant, foreground: bool, room: Option<u64>) -> Result<(), Instant> {
        while self
            .requests
            .front()
            .is_some_and(|(at, _)| *at + REQUEST_WINDOW <= now)
        {
            self.requests.pop_front();
        }

        let total = (self.requests.len() >= REQUESTS_PER_WINDOW)
            .then(|| self.requests[0].0 + REQUEST_WINDOW);
        // Keep enough capacity for the selected room's normal cadence.
        let background = if foreground {
            None
        } else {
            let mut background = self.requests.iter().filter(|(_, active)| !active);
            let first = background.next();
            first
                .filter(|_| background.count() + 1 >= BACKGROUND_REQUESTS_PER_WINDOW)
                .map(|(at, _)| *at + REQUEST_WINDOW)
        };
        self.rooms.retain(|_, deadline| *deadline > now);
        let channel = room.and_then(|id| self.rooms.get(&id).copied());
        if let Some(deadline) = total.max(background).max(channel) {
            return Err(deadline);
        }
        self.requests.push_back((now, foreground));
        if let Some(room) = room {
            self.rooms.insert(room, now + FOREGROUND_INTERVAL);
        }
        Ok(())
    }
}

impl DirectFeed {
    fn claim_history_request(&self, foreground: bool, room: Option<u64>) -> Result<(), Instant> {
        self.history_budget
            .lock()
            .expect("Kick history request budget")
            .claim(Instant::now(), foreground, room)
    }

    async fn wait_for_history_request(
        &self,
        room: Option<u64>,
        selected: &mut watch::Receiver<Option<String>>,
        selection: &str,
    ) -> Result<(), Failure> {
        loop {
            self.check_rate_limit()?;
            let foreground = selected.borrow_and_update().as_deref() == Some(selection);
            let Err(deadline) = self.claim_history_request(foreground, room) else {
                return Ok(());
            };
            tokio::select! {
                _ = sleep_until(deadline) => {}
                _ = selected.changed() => {}
            }
        }
    }
}

async fn wait_for_poll(
    selected: &mut watch::Receiver<Option<String>>,
    selection: &str,
    last_poll: Instant,
) {
    loop {
        let foreground = selected.borrow_and_update().as_deref() == Some(selection);
        let interval = if foreground {
            FOREGROUND_INTERVAL
        } else {
            BACKGROUND_INTERVAL
        };
        tokio::select! {
            biased;
            change = selected.wait_for(|chat| (chat.as_deref() == Some(selection)) != foreground) => {
                if change.is_err() || !foreground {
                    return;
                }
            }
            _ = sleep_until(last_poll + interval) => return,
        }
    }
}

#[derive(Deserialize)]
struct Page {
    messages: Vec<Value>,
    cursor: Option<String>,
}

async fn page(feed: &DirectFeed, room: Room, cursor: Option<&str>) -> Result<Page, Failure> {
    // History uses Kick's channel ID for both the URL and chat_id. The socket uses chatroom_id.
    let url = feed
        .endpoints
        .realtime
        .join(&format!("../chat/{}/history", room.channel))
        .unwrap();
    let mut request = feed.http.get(url);
    if let Some(value) = cursor {
        request = request.query(&[("cursor", value)]);
    }
    let response = feed.request(request).await?;
    if !response.status().is_success() {
        return Err(Failure::Unsupported);
    }
    response
        .json::<Data<Page>>()
        .await
        .map(|data| data.data)
        .map_err(|_| Failure::Unsupported)
}

fn message(value: Value, room: Room) -> Option<(MessageEvent, DateTime<FixedOffset>)> {
    let event: MessageEvent = serde_json::from_value(value).ok()?;
    if event.chat_id != Some(room.channel) {
        return None;
    }
    let at = DateTime::parse_from_rfc3339(&event.created_at).ok()?;
    Some((event, at))
}

pub(super) async fn recent(
    feed: &DirectFeed,
    room: Room,
    before: DateTime<Utc>,
    selection: &str,
) -> Vec<MessageEvent> {
    let mut selected = feed.selected_chat.subscribe();
    if feed
        .wait_for_history_request(Some(room.channel), &mut selected, selection)
        .await
        .is_err()
    {
        return Vec::new();
    }
    let Ok(page) = page(feed, room, None).await else {
        return Vec::new();
    };
    page.messages
        .into_iter()
        .take(100)
        .filter_map(|value| {
            let (event, at) = message(value, room)?;
            (at < before).then_some(event)
        })
        .rev()
        .collect()
}

#[derive(Default)]
pub(super) struct History {
    initialized: bool,
    newest: Option<DateTime<FixedOffset>>,
}

impl History {
    pub(super) async fn listen(
        &mut self,
        feed: &DirectFeed,
        room: Room,
        reader: &Reader,
        seen: &mut RecentMessages,
        retry: &mut Duration,
    ) -> Result<(), Failure> {
        let mut connected = false;
        let mut selected = feed.selected_chat.subscribe();
        loop {
            self.poll(feed, room, reader, seen, &mut selected).await?;
            if !connected {
                reader.reception(None);
                reader.history_ready();
                connected = true;
            }
            *retry = Duration::from_secs(1);
            wait_for_poll(&mut selected, &reader.selection, Instant::now()).await;
        }
    }

    async fn poll(
        &mut self,
        feed: &DirectFeed,
        room: Room,
        reader: &Reader,
        seen: &mut RecentMessages,
        selected: &mut watch::Receiver<Option<String>>,
    ) -> Result<(), Failure> {
        let mut cursor: Option<String> = None;
        let mut batch = Vec::new();
        let mut newest = self.newest;
        // Recover overlap during bursts, while bounding requests after a long disconnection.
        'pages: for _ in 0..4 {
            // Pagination shares the global budget without restarting the room cooldown.
            feed.wait_for_history_request(
                cursor.is_none().then_some(room.channel),
                selected,
                &reader.selection,
            )
            .await?;
            let page = page(feed, room, cursor.as_deref()).await?;
            for value in page.messages {
                let Some((event, at)) = message(value, room) else {
                    continue;
                };
                if seen.contains_message(&event.id) || self.newest.is_some_and(|last| at < last) {
                    break 'pages;
                }
                newest = Some(newest.map_or(at, |last| last.max(at)));
                batch.push(event);
            }
            if self.newest.is_none() || page.cursor.is_none() || cursor == page.cursor {
                break;
            }
            cursor = page.cursor;
        }
        for event in batch.into_iter().rev() {
            deliver_message(event, room, reader, seen, !self.initialized);
        }
        self.newest = newest;
        self.initialized = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{task::yield_now, time::advance};

    #[test]
    fn background_pages_leave_room_for_the_selected_chat_in_the_shared_budget() {
        let mut budget = RequestBudget::default();
        let now = Instant::now();
        for _ in 0..BACKGROUND_REQUESTS_PER_WINDOW {
            assert_eq!(budget.claim(now, false, None), Ok(()));
        }
        assert_eq!(budget.claim(now, false, None), Err(now + REQUEST_WINDOW));

        let later = now + Duration::from_secs(5);
        for _ in BACKGROUND_REQUESTS_PER_WINDOW..REQUESTS_PER_WINDOW {
            assert_eq!(budget.claim(later, true, None), Ok(()));
        }
        assert_eq!(budget.claim(later, true, None), Err(now + REQUEST_WINDOW));
        assert_eq!(budget.claim(later, false, None), Err(now + REQUEST_WINDOW));

        let reset = now + REQUEST_WINDOW;
        assert_eq!(budget.claim(reset, false, None), Ok(()));
        assert_eq!(budget.claim(reset, true, None), Ok(()));
    }

    #[test]
    fn reopening_a_room_keeps_its_cooldown_without_delaying_other_rooms_or_pages() {
        let mut budget = RequestBudget::default();
        let now = Instant::now();
        assert_eq!(budget.claim(now, true, Some(87)), Ok(()));
        for seconds in 0..4 {
            assert_eq!(
                budget.claim(now + Duration::from_secs(seconds), true, Some(87)),
                Err(now + FOREGROUND_INTERVAL)
            );
        }
        assert_eq!(budget.claim(now, true, Some(88)), Ok(()));
        assert_eq!(budget.claim(now, true, None), Ok(()));
        assert_eq!(
            budget.claim(now + FOREGROUND_INTERVAL, true, Some(87)),
            Ok(())
        );
    }

    #[tokio::test(start_paused = true)]
    async fn selecting_a_background_chat_wakes_its_poll_immediately() {
        let (sender, mut selected) = watch::channel(None);
        let last_poll = Instant::now();
        let waiting = tokio::spawn(async move {
            wait_for_poll(&mut selected, "room", last_poll).await;
            Instant::now()
        });
        yield_now().await;
        advance(FOREGROUND_INTERVAL * 2).await;
        assert!(!waiting.is_finished());
        sender.send_replace(Some("room".to_owned()));
        assert_eq!(waiting.await.unwrap(), last_poll + FOREGROUND_INTERVAL * 2);

        let mut selected = sender.subscribe();
        let last_poll = Instant::now();
        wait_for_poll(&mut selected, "room", last_poll).await;
        assert_eq!(Instant::now(), last_poll + FOREGROUND_INTERVAL);
    }

    #[tokio::test(start_paused = true)]
    async fn switching_away_defers_the_next_poll_to_the_background_deadline() {
        let (sender, mut selected) = watch::channel(Some("room".to_owned()));
        let last_poll = Instant::now();
        let waiting = tokio::spawn(async move {
            wait_for_poll(&mut selected, "room", last_poll).await;
            Instant::now()
        });
        yield_now().await;
        advance(Duration::from_secs(1)).await;
        sender.send_replace(Some("other".to_owned()));
        assert_eq!(waiting.await.unwrap(), last_poll + BACKGROUND_INTERVAL);
    }
}
