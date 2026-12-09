use std::{collections::BTreeMap, io};

use chrono::{Days, NaiveDate};
use serde::Serialize;

use super::{Workspace, focused_time::FocusedChatTimes};

#[cfg(test)]
mod tests;

const FILE: &str = "messages-by-day.json";
type DailyCounts = BTreeMap<NaiveDate, u64>;

#[derive(Serialize)]
pub(crate) struct DayCount {
    date: NaiveDate,
    count: u64,
}

#[derive(Serialize)]
pub(crate) struct EmoteCount {
    name: String,
    count: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatStatistics {
    focused_time: Option<FocusedChatTimes>,
    days: Vec<DayCount>,
    messages_by_day: DailyCounts,
    favorite_emotes: Vec<EmoteCount>,
}

impl Workspace {
    pub(crate) fn record_message_sent(&self, day: NaiveDate) -> io::Result<()> {
        let _lock = self.lock_file("messages-by-day.lock")?;
        let mut counts: DailyCounts = self.read_settings(FILE)?;
        let count = counts.entry(day).or_default();
        *count = count.saturating_add(1);
        self.save_settings(FILE, &counts)
    }

    pub(crate) fn chat_statistics(&self, today: NaiveDate) -> io::Result<ChatStatistics> {
        let mut counts: DailyCounts = self.read_settings(FILE)?;
        counts.retain(|date, count| *date <= today && *count > 0);
        let days = (0..7)
            .map(|offset| {
                let date = today - Days::new(offset);
                DayCount {
                    date,
                    count: counts.get(&date).copied().unwrap_or_default(),
                }
            })
            .collect();

        let mut favorite_emotes: Vec<_> = self
            .emote_usage()?
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .map(|(name, count)| EmoteCount { name, count })
            .collect();
        favorite_emotes
            .sort_unstable_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
        favorite_emotes.truncate(5);
        Ok(ChatStatistics {
            focused_time: self.focused_chat_times().ok(),
            days,
            messages_by_day: counts,
            favorite_emotes,
        })
    }
}
