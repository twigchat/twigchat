use std::{collections::BTreeMap, io};

use serde::{Deserialize, Serialize};

use super::{Platform, Workspace};

const FILE: &str = "focused-chat-ms.json";

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(crate) struct FocusedChannel {
    #[serde(default)]
    platform: Platform,
    id: String,
    login: String,
}

impl FocusedChannel {
    fn key(&self) -> String {
        // Bare broadcaster IDs already hold the viewer's saved Twitch time.
        match self.platform {
            Platform::Twitch => self.id.clone(),
            Platform::Kick => format!("{}:{}", self.platform.as_str(), self.id),
        }
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
struct ChannelTime {
    login: String,
    ms: u64,
}

type ChannelTimes = BTreeMap<String, ChannelTime>;

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FocusedChatTimes {
    by_channel: ChannelTimes,
    earlier_ms: u64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SavedTime {
    Total(u64),
    ByChannel(FocusedChatTimes),
}

fn add_time(times: &mut ChannelTimes, id: &str, login: &str, ms: u64) {
    if ms > 0 {
        let entry = times.entry(id.to_owned()).or_default();
        login.clone_into(&mut entry.login);
        entry.ms = entry.ms.saturating_add(ms);
    }
}

#[derive(Default)]
pub(super) struct FocusedTime {
    active: Option<(FocusedChannel, u64)>,
    unsaved: ChannelTimes,
}

impl FocusedTime {
    fn set_active(&mut self, channel: Option<FocusedChannel>, now: u64) {
        if self.active.as_ref().map(|(chat, _)| chat) == channel.as_ref() {
            return;
        }
        if let Some((chat, start)) = self.active.take() {
            add_time(
                &mut self.unsaved,
                &chat.key(),
                &chat.login,
                now.saturating_sub(start),
            );
        }
        self.active = channel.map(|chat| (chat, now));
    }
}

#[cfg(windows)]
fn awake_millis() -> u64 {
    use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

    let mut ticks = 0;
    // The output pointer is valid. Windows returns awake time in 100 ns units.
    unsafe { QueryUnbiasedInterruptTime(&mut ticks) };
    ticks / 10_000
}

#[cfg(not(windows))]
fn awake_millis() -> u64 {
    use std::{sync::LazyLock, time::Instant};

    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_millis() as u64
}

impl Workspace {
    pub(crate) fn set_chat_focused(&self, channel: Option<FocusedChannel>) -> bool {
        let mut time = self.focused_time.lock().unwrap();
        time.set_active(channel, awake_millis());
        !time.unsaved.is_empty()
    }

    pub(super) fn focused_chat_times(&self) -> io::Result<FocusedChatTimes> {
        // Serialize saves and reports. Focus changes stay in memory while the file is written.
        let _file = self.lock_file("focused-chat.lock")?;
        let mut saved = match self.read_settings::<Option<SavedTime>>(FILE)? {
            Some(SavedTime::Total(earlier_ms)) => FocusedChatTimes {
                earlier_ms,
                ..Default::default()
            },
            Some(SavedTime::ByChannel(times)) => times,
            None => FocusedChatTimes::default(),
        };
        let (unsaved, running) = {
            let time = self.focused_time.lock().unwrap();
            let running = time
                .active
                .as_ref()
                .map(|(chat, start)| (chat.clone(), awake_millis().saturating_sub(*start)));
            (time.unsaved.clone(), running)
        };
        if !unsaved.is_empty() {
            for (id, delta) in &unsaved {
                add_time(&mut saved.by_channel, id, &delta.login, delta.ms);
            }
            self.save_settings(FILE, &saved)?;
            // Intervals completed during the write still belong to the next save.
            self.focused_time
                .lock()
                .unwrap()
                .unsaved
                .retain(|id, pending| {
                    if let Some(written) = unsaved.get(id) {
                        pending.ms -= written.ms;
                    }
                    pending.ms > 0
                });
        }
        if let Some((chat, ms)) = running {
            add_time(&mut saved.by_channel, &chat.key(), &chat.login, ms);
        }
        Ok(saved)
    }

    pub(crate) fn save_focused_chat_time(&self) -> io::Result<()> {
        self.focused_chat_times().map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_chats_and_renaming_a_channel_preserve_each_interval_once() {
        let mut time = FocusedTime::default();
        for (channel, now) in [
            (None, 0),
            (Some(("1", "pond")), 100),
            (Some(("1", "pond")), 150),
            (Some(("2", "fern")), 510),
            (None, 580),
            (Some(("1", "newpond")), 9000),
            (None, 9100),
        ] {
            time.set_active(
                channel.map(|(id, login)| FocusedChannel {
                    platform: Platform::Twitch,
                    id: id.into(),
                    login: login.into(),
                }),
                now,
            );
        }
        assert_eq!(time.unsaved["1"].ms, 510);
        assert_eq!(time.unsaved["1"].login, "newpond");
        assert_eq!(time.unsaved["2"].ms, 70);
        assert!(time.active.is_none());
    }

    #[test]
    fn failed_saves_keep_elapsed_time_and_concurrent_flushes_save_it_once() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = Workspace::new(directory.path().into());
        add_time(
            &mut workspace.focused_time.lock().unwrap().unsaved,
            "1",
            "pond",
            875,
        );
        let file = directory.path().join(FILE);
        std::fs::write(&file, b"{").unwrap();
        assert!(workspace.save_focused_chat_time().is_err());
        std::fs::write(&file, b"125").unwrap();
        std::thread::scope(|threads| {
            for _ in 0..3 {
                threads.spawn(|| {
                    assert_eq!(
                        workspace.focused_chat_times().unwrap().by_channel["1"].ms,
                        875
                    )
                });
            }
        });
        let reopened = Workspace::new(directory.path().into());
        let times = reopened.focused_chat_times().unwrap();
        assert_eq!(times.earlier_ms, 125);
        assert_eq!(times.by_channel["1"].ms, 875);
    }

    #[test]
    fn matching_platform_ids_accumulate_in_separate_rows_after_a_legacy_save() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join(FILE),
            br#"{"byChannel":{"5":{"login":"pond","ms":3000}},"earlierMs":25}"#,
        )
        .unwrap();
        let workspace = Workspace::new(directory.path().into());
        let mut time = workspace.focused_time.lock().unwrap();
        for (platform, now) in [(Platform::Kick, 100), (Platform::Twitch, 1100)] {
            time.set_active(
                Some(FocusedChannel {
                    platform,
                    id: "5".into(),
                    login: "pond".into(),
                }),
                now,
            );
        }
        time.set_active(None, 1350);
        drop(time);
        workspace.save_focused_chat_time().unwrap();
        let saved = Workspace::new(directory.path().into())
            .focused_chat_times()
            .unwrap();
        assert_eq!(saved.by_channel["5"].ms, 3250);
        assert_eq!(saved.by_channel["kick:5"].ms, 1000);
        assert_eq!(saved.earlier_ms, 25);
    }
}
