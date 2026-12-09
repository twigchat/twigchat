use url::Url;
use windows::{
    Data::Xml::Dom::{XmlDocument, XmlElement},
    UI::Notifications::{ToastNotification, ToastNotificationManager},
    core::{HSTRING, Interface, Result, h},
};

fn toast(heading: &str, body: &str, icon: &Url) -> Result<ToastNotification> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(h!(r#"<toast activationType="protocol" launch="twigchat://open"><visual><binding template="ToastGeneric"><image placement="appLogoOverride"/><text/><text/></binding></visual></toast>"#))?;
    xml.GetElementsByTagName(h!("image"))?
        .Item(0)?
        .cast::<XmlElement>()?
        .SetAttribute(h!("src"), &HSTRING::from(icon.as_str()))?;
    let lines = xml.GetElementsByTagName(h!("text"))?;
    lines.Item(0)?.SetInnerText(&HSTRING::from(heading))?;
    lines.Item(1)?.SetInnerText(&HSTRING::from(body))?;
    ToastNotification::CreateToastNotification(&xml)
}

pub(super) fn show(app_id: &str, heading: &str, body: &str, icon: &Url) -> Result<()> {
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?;
    notifier.Show(&toast(heading, body, icon)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_branded_toast_with_literal_stream_text() {
        let icon = Url::parse("file:///C:/Twigchat/icons/icon.png").unwrap();
        let notice = toast("Łódź changed category", "Art & <games>", &icon).unwrap();
        let xml = notice.Content().unwrap();
        let attribute = |tag, name| {
            xml.GetElementsByTagName(tag)
                .unwrap()
                .Item(0)
                .unwrap()
                .cast::<XmlElement>()
                .unwrap()
                .GetAttribute(name)
                .unwrap()
        };
        assert_eq!(attribute(h!("toast"), h!("launch")), "twigchat://open");
        assert_eq!(attribute(h!("image"), h!("src")), icon.as_str());
        let lines = xml.GetElementsByTagName(h!("text")).unwrap();
        assert_eq!(
            lines.Item(0).unwrap().InnerText().unwrap(),
            "Łódź changed category"
        );
        assert_eq!(lines.Item(1).unwrap().InnerText().unwrap(), "Art & <games>");
    }
}
