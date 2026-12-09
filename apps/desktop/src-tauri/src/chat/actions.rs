// Keep the command separator out of displayed text, preserving the action body's spacing.
pub(super) fn action_body(text: &str) -> Option<&str> {
    let (command, body) = text.trim_start().split_once(char::is_whitespace)?;
    (command.eq_ignore_ascii_case("/me") && !body.trim().is_empty()).then_some(body)
}
