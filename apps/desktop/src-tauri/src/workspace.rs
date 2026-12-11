use std::{fs, io, path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};

const JOINED_CHANNELS: &str = "joined-channels.json";

mod appearance;
pub(crate) use appearance::ChatAppearance;
mod emote_usage;
pub(crate) use emote_usage::EmoteUsage;
pub(crate) mod filters;
mod focused_time;
pub(crate) use focused_time::FocusedChannel;
pub(crate) mod kick_subscriptions;
pub(crate) mod notepad;
pub(crate) mod statistics;
pub(crate) mod stream_links;
pub(crate) mod user_scripts;
pub(crate) mod window_sizes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Platform {
    #[default]
    Twitch,
    Kick,
}

impl Platform {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Twitch => "twitch",
            Self::Kick => "kick",
        }
    }

    fn is_twitch(&self) -> bool {
        *self == Self::Twitch
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChannelProfile {
    #[serde(default, skip_serializing_if = "Platform::is_twitch")]
    pub(crate) platform: Platform,
    pub(crate) id: String,
    pub(crate) login: String,
    pub(crate) display_name: String,
    pub(crate) avatar_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JoinedChannel {
    #[serde(default)]
    pub(crate) membership_id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) keep_connection: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) local_slow_mode: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) mention_sounds_muted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) go_live_muted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) category_change_notifications: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) stream_links: Vec<stream_links::StreamLink>,
    #[serde(flatten)]
    pub(crate) profile: ChannelProfile,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ChannelPreference {
    KeepConnection,
    LocalSlowMode,
    MentionSoundsMuted,
    GoLiveMuted,
    CategoryChangeNotifications,
}

impl ChannelProfile {
    fn fill_missing(&mut self, previous: Option<&Self>) {
        if self.display_name.is_empty() {
            self.display_name = previous
                .map(|profile| profile.display_name.as_str())
                .filter(|name| !name.is_empty())
                .unwrap_or(&self.login)
                .to_owned();
        }
        if self.avatar_url.is_empty()
            && let Some(previous) = previous
        {
            self.avatar_url.clone_from(&previous.avatar_url);
        }
    }
}

pub(crate) struct Workspace {
    directory: PathBuf,
    focused_time: Mutex<focused_time::FocusedTime>,
}

impl Workspace {
    pub(crate) fn directory(&self) -> &std::path::Path {
        &self.directory
    }

    pub(crate) fn browser_profiles(&self) -> PathBuf {
        self.directory.join("stream-link-profiles")
    }

    pub(crate) fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            focused_time: Mutex::default(),
        }
    }

    pub(crate) fn list(&self) -> Result<Vec<JoinedChannel>, String> {
        let error = "Couldn't read the saved channel list on this PC.";
        let bytes = match fs::read(self.directory.join(JOINED_CHANNELS)) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err(error.into()),
        };
        let mut channels: Vec<JoinedChannel> = serde_json::from_slice(&bytes).map_err(|_| error)?;
        for channel in &mut channels {
            if channel.membership_id.is_empty() {
                // All windows must derive the same identity for entries saved by older builds.
                channel.membership_id = match channel.profile.platform {
                    Platform::Twitch => format!("legacy-{}", channel.profile.id),
                    Platform::Kick => format!("legacy-kick-{}", channel.profile.id),
                };
            }
        }
        Ok(channels)
    }

    pub(crate) fn list_for(&self, platform: Platform) -> Result<Vec<JoinedChannel>, String> {
        let mut channels = self.list()?;
        channels.retain(|entry| entry.profile.platform == platform);
        Ok(channels)
    }

    pub(crate) fn saved_channel(
        &self,
        platform: Platform,
        id: &str,
        membership: &str,
    ) -> Result<Option<JoinedChannel>, String> {
        let _lock = self
            .lock_file("joined-channels.lock")
            .map_err(|_| "Couldn't read the saved channel list on this PC.")?;
        Ok(self.list()?.into_iter().find(|channel| {
            channel.profile.platform == platform
                && channel.profile.id == id
                && channel.membership_id == membership
        }))
    }

    /// Apply a lookup only if its starting membership (or absence) is still current.
    pub(crate) fn resolve(
        &self,
        profile: ChannelProfile,
        expected_membership: Option<&str>,
    ) -> Result<Option<JoinedChannel>, String> {
        self.resolve_if(profile, |current| current == expected_membership, || Ok(()))
    }

    pub(crate) fn resolve_if<G>(
        &self,
        profile: ChannelProfile,
        accepts: impl FnOnce(Option<&str>) -> bool,
        before_commit: impl FnOnce() -> Result<G, String>,
    ) -> Result<Option<JoinedChannel>, String> {
        self.edit(
            |channels| resolve_profile(channels, profile, accepts),
            before_commit,
        )
    }

    /// IRC identifies a login directly. A competing join may have claimed that login
    /// since the guest connection started, even if this broadcaster ID is still absent.
    pub(crate) fn resolve_guest<G>(
        &self,
        profile: ChannelProfile,
        expected_membership: Option<&str>,
        before_commit: impl FnOnce() -> Result<G, String>,
    ) -> Result<Option<JoinedChannel>, String> {
        self.edit(
            |channels| {
                if channels.iter().any(|saved| {
                    saved.profile.platform == profile.platform
                        && saved.profile.login == profile.login
                        && saved.profile.id != profile.id
                }) {
                    return None;
                }
                resolve_profile(channels, profile, |current| current == expected_membership)
            },
            before_commit,
        )
    }
    pub(crate) fn leave(
        &self,
        platform: Platform,
        id: &str,
        membership_id: &str,
    ) -> Result<bool, String> {
        self.edit(
            |channels| {
                let previous = channels.len();
                channels.retain(|entry| {
                    entry.profile.platform != platform
                        || entry.profile.id != id
                        || entry.membership_id != membership_id
                });
                channels.len() != previous
            },
            || Ok(()),
        )
    }

    pub(crate) fn move_channel(
        &self,
        membership: &str,
        target: &str,
        after: bool,
    ) -> Result<(), String> {
        self.edit(
            |channels| {
                let index_of = |id: &str| channels.iter().position(|c| c.membership_id == id);
                let (Some(from), Some(to)) = (index_of(membership), index_of(target)) else {
                    return;
                };
                if from != to {
                    let channel = channels.remove(from);
                    let index = to - usize::from(from < to) + usize::from(after);
                    channels.insert(index, channel);
                }
            },
            || Ok(()),
        )
    }

    pub(crate) fn set_channel_preference(
        &self,
        membership_id: &str,
        preference: ChannelPreference,
        enabled: bool,
    ) -> Result<(), String> {
        self.edit(
            |channels| {
                if let Some(channel) = channels
                    .iter_mut()
                    .find(|channel| channel.membership_id == membership_id)
                {
                    match preference {
                        ChannelPreference::KeepConnection => channel.keep_connection = enabled,
                        ChannelPreference::LocalSlowMode => channel.local_slow_mode = enabled,
                        ChannelPreference::MentionSoundsMuted => {
                            channel.mention_sounds_muted = enabled
                        }
                        ChannelPreference::GoLiveMuted => channel.go_live_muted = enabled,
                        ChannelPreference::CategoryChangeNotifications => {
                            channel.category_change_notifications = enabled
                        }
                    }
                }
            },
            || Ok(()),
        )
    }

    fn edit<T, G>(
        &self,
        change: impl FnOnce(&mut Vec<JoinedChannel>) -> T,
        before_commit: impl FnOnce() -> Result<G, String>,
    ) -> Result<T, String> {
        let save_error = "Couldn't save the joined channels on this PC.";
        // The data file is atomically replaced. Lock a stable file across the read and write.
        let _lock = self
            .lock_file("joined-channels.lock")
            .map_err(|_| save_error)?;

        let saved = self.list()?;
        let mut channels = saved.clone();
        let result = change(&mut channels);
        if channels != saved {
            let temporary = self.stage_json(&channels).map_err(|_| save_error)?;
            // Keep the reader's permit only across the atomic replacement. Waiting for
            // another process and flushing staged bytes must never block Close or sign-in.
            let _permit = before_commit()?;
            temporary
                .persist(self.directory.join(JOINED_CHANNELS))
                .map_err(|_| save_error)?;
        }
        Ok(result)
    }

    fn lock_file(&self, name: &str) -> io::Result<fs::File> {
        fs::create_dir_all(&self.directory)?;
        let file = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.directory.join(name))?;
        file.lock()?;
        Ok(file)
    }

    fn stage_json(&self, value: &impl Serialize) -> io::Result<tempfile::NamedTempFile> {
        use std::io::Write;
        let mut temporary = tempfile::NamedTempFile::new_in(&self.directory)?;
        let bytes = serde_json::to_vec(value)?;
        temporary.write_all(&bytes)?;
        temporary.as_file().sync_all()?;
        Ok(temporary)
    }

    fn read_settings<T: serde::de::DeserializeOwned + Default>(&self, file: &str) -> io::Result<T> {
        match fs::read(self.directory.join(file)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
            Err(error) => Err(error),
        }
    }

    fn save_settings(&self, file: &str, value: &impl Serialize) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        self.stage_json(value)?.persist(self.directory.join(file))?;
        Ok(())
    }
}

fn resolve_profile(
    channels: &mut Vec<JoinedChannel>,
    mut profile: ChannelProfile,
    accepts: impl FnOnce(Option<&str>) -> bool,
) -> Option<JoinedChannel> {
    let saved = channels
        .iter_mut()
        .find(|saved| saved.profile.platform == profile.platform && saved.profile.id == profile.id);
    if !accepts(saved.as_ref().map(|entry| entry.membership_id.as_str())) {
        return None;
    }
    profile.fill_missing(saved.as_ref().map(|entry| &entry.profile));
    if let Some(saved) = saved {
        stream_links::rename_channel_link(saved, &profile.login);
        saved.profile = profile;
        return Some(saved.clone());
    }
    let entry = JoinedChannel {
        keep_connection: false,
        local_slow_mode: false,
        mention_sounds_muted: false,
        go_live_muted: false,
        category_change_notifications: false,
        stream_links: vec![stream_links::StreamLink::channel(
            profile.platform,
            &profile.login,
        )],
        membership_id: format!("{:032x}", rand::random::<u128>()),
        profile,
    };
    channels.push(entry.clone());
    Some(entry)
}

#[cfg(test)]
mod tests;
