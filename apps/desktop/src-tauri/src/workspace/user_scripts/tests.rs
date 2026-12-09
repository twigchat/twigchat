use super::*;

#[test]
fn the_default_twitch_script_stays_disabled_or_removed_after_reopening() {
    let directory = tempfile::tempdir().unwrap();
    let reopen = || Workspace::new(directory.path().into());
    let scripts = reopen().user_scripts().unwrap();
    let [script] = scripts.as_slice() else {
        panic!("expected one default user script");
    };
    assert_eq!(script.name, "Hide collapsed Twitch sidebar");
    assert!(script.enabled);
    let rules = Metadata::parse(&script.source).unwrap();
    assert!(rules.top_level_only());
    let rules = serde_json::to_value(rules).unwrap();
    assert_eq!(
        rules["matches"],
        serde_json::json!(["https://*.twitch.tv/*"])
    );

    reopen()
        .edit_user_scripts(Edit::Enable {
            name: script.name.clone(),
            enabled: false,
        })
        .unwrap();
    assert!(!reopen().user_scripts().unwrap()[0].enabled);
    reopen()
        .edit_user_scripts(Edit::Remove {
            name: script.name.clone(),
        })
        .unwrap();
    assert!(reopen().user_scripts().unwrap().is_empty());
}

#[test]
fn edits_persist_multiline_source_and_enabled_state_across_reopens() {
    let directory = tempfile::tempdir().unwrap();
    let reopen = || Workspace::new(directory.path().into());
    reopen()
        .save_settings(FILE, &Vec::<UserScript>::new())
        .unwrap();
    let source = "// ==UserScript==\r\n// @match *://*.twitch.tv/*\r\n// @grant none\r\n// ==/UserScript==\r\n// comment\r\nwindow.theme = 'night'";
    let add = || Edit::Add {
        name: " Theme ".into(),
        source: source.into(),
    };
    assert!(reopen().user_scripts().unwrap().is_empty());
    reopen().edit_user_scripts(add()).unwrap();
    assert!(reopen().edit_user_scripts(add()).is_err());
    let toggle = Edit::Enable {
        name: "Theme".into(),
        enabled: false,
    };
    reopen().edit_user_scripts(toggle).unwrap();
    let scripts = reopen().user_scripts().unwrap();
    assert_eq!(scripts.len(), 1);
    assert_eq!(scripts[0].source, source);
    assert!(!scripts[0].enabled);
    reopen()
        .edit_user_scripts(Edit::Remove {
            name: "Theme".into(),
        })
        .unwrap();
    assert!(reopen().user_scripts().unwrap().is_empty());
}

#[test]
fn parses_escaped_and_plain_headers_and_reports_unsupported_execution_rules() {
    for (marker, pattern) in [("", "*://*.twitch.tv/*"), ("\\", "\\*://\\*.twitch.tv/\\*")] {
        let header = format!(
            "// ==UserScript=={marker}\n// @match {pattern}{marker}\n// @run-at document-start{marker}\n// @inject-into page{marker}\n// @grant none{marker}\n// ==/UserScript=="
        );
        let rules = serde_json::to_value(Metadata::parse(&header).unwrap()).unwrap();
        assert_eq!(rules["matches"], serde_json::json!(["*://*.twitch.tv/*"]));
        assert_eq!(rules["runAt"], "document-start");
    }
    for rule in [
        "@grant GM_getValue",
        "@include *",
        "@match *://bad*host/*",
        "@require https://example.org/a.js",
    ] {
        assert!(
            Metadata::parse(&format!("// ==UserScript==\n// {rule}\n// ==/UserScript==")).is_err()
        );
    }
}
