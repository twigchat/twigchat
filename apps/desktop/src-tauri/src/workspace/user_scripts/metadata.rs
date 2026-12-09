use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Metadata {
    matches: Vec<String>,
    excludes: Vec<String>,
    run_at: String,
    noframes: bool,
}

impl Metadata {
    pub(crate) fn top_level_only(&self) -> bool {
        self.noframes
    }

    pub(crate) fn parse(source: &str) -> Result<Self, String> {
        let mut rules = Self {
            matches: Vec::new(),
            excludes: Vec::new(),
            run_at: "document-idle".into(),
            noframes: false,
        };
        let mut lines = source.trim_start().lines().map(str::trim);
        if let Some(marker) =
            lines.find(|line| matches!(*line, "// ==UserScript==" | "// ==UserScript==\\"))
        {
            // Some Markdown copies escape the header's newlines and wildcards.
            let escaped = marker.ends_with('\\');
            let mut closed = false;
            for line in lines {
                let line = if escaped {
                    line.trim_end_matches('\\').trim_end()
                } else {
                    line
                };
                if line == "// ==/UserScript==" {
                    closed = true;
                    break;
                }
                let Some(entry) = line
                    .strip_prefix("//")
                    .map(str::trim_start)
                    .and_then(|line| line.strip_prefix('@'))
                else {
                    continue;
                };
                let (key, value) = entry.split_once(char::is_whitespace).unwrap_or((entry, ""));
                let value = value.trim();
                match key {
                    "match" | "exclude-match" => {
                        let pattern = if escaped {
                            value.replace("\\*", "*")
                        } else {
                            value.into()
                        };
                        if !valid_pattern(&pattern) {
                            return Err(format!("Unsupported @{key} pattern: {value}"));
                        }
                        if key == "match" {
                            &mut rules.matches
                        } else {
                            &mut rules.excludes
                        }
                        .push(pattern);
                    }
                    "run-at"
                        if matches!(value, "document-start" | "document-end" | "document-idle") =>
                    {
                        rules.run_at = value.into()
                    }
                    "noframes" => rules.noframes = true,
                    "grant" if value == "none" => (),
                    "inject-into" if value == "page" => (),
                    "run-at" | "grant" | "require" | "resource" | "include" | "exclude"
                    | "inject-into" | "sandbox" | "run-in" | "webRequest" | "unwrap" => {
                        return Err(format!("This script uses unsupported @{key} {value}."));
                    }
                    _ => (),
                }
            }
            if !closed {
                return Err("The userscript header is missing its closing line.".into());
            }
        }
        if rules.matches.is_empty() {
            rules.matches.push("*://*.twitch.tv/*".into());
        }
        Ok(rules)
    }
}

fn valid_pattern(pattern: &str) -> bool {
    if pattern == "<all_urls>" {
        return true;
    }
    let Some((scheme, rest)) = pattern.split_once("://") else {
        return false;
    };
    let Some((host, _)) = rest.split_once('/') else {
        return false;
    };
    let domain = host.strip_prefix("*.").unwrap_or(host);
    matches!(scheme, "*" | "http" | "https")
        && (host == "*"
            || domain.split('.').all(|label| {
                !label.is_empty()
                    && label
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            }))
}
