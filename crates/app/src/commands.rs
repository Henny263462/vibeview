use gpui::Keystroke;
use vibeview_lang::t;

pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub keys: &'static str,
}

const fn c(id: &'static str, title: &'static str, icon: &'static str, keys: &'static str) -> Command {
    Command { id, title, icon, keys }
}

pub const COMMANDS: &[Command] = &[
    c("app.open", "Open PDF", "folder", "ctrl-o"),
    c("app.side", "Show or hide the sidebar", "side", "ctrl-b"),
    c("app.look", "Switch between light and dark", "sun", ""),
    c("app.full", "Full screen", "max", "f11"),
    c("app.settings", "Settings", "gear", "ctrl-,"),
    c("app.update", "Check for updates", "sync", ""),
    c("app.restart", "Restart VibeView", "sync", ""),
    c("app.more", "More", "more", ""),
    c("file.save", "Save", "save", "ctrl-s"),
    c("file.copy", "Save as", "copy", "ctrl-shift-s"),
    c("file.print", "Print", "print", "ctrl-p"),
    c("file.reveal", "Show in Explorer", "folder", ""),
    c("tab.close", "Close tab", "x", "ctrl-w"),
    c("tab.back", "Reopen closed tab", "restore", "ctrl-shift-t"),
    c("tab.next", "Next tab", "right", "ctrl-tab"),
    c("tab.last", "Previous tab", "left", "ctrl-shift-tab"),
    c("go.back", "Back to where you were", "back", "alt-left"),
    c("go.page", "Go to page", "hash", "ctrl-g"),
    c("edit.undo", "Undo", "undo", "ctrl-z"),
    c("edit.redo", "Redo", "redo", "ctrl-y"),
    c("edit.copy", "Copy", "copy", "ctrl-c"),
    c("edit.all", "Select the text of this page", "text", "ctrl-a"),
    c("edit.delete", "Delete selection", "trash", "delete"),
    c("text.find", "Find", "search", "ctrl-f"),
    c("text.mark", "Highlight text", "marker", "ctrl-h"),
    c("tool.point", "Select text and drawings", "select", "alt-1"),
    c("tool.hand", "Hand", "hand", "alt-2"),
    c("tool.pen", "Pen", "pen", "alt-3"),
    c("tool.rub", "Eraser", "eraser", "alt-4"),
    c("tool.lasso", "Lasso", "lasso", "alt-5"),
    c("tool.line", "Line", "line", "alt-6"),
    c("tool.arrow", "Arrow", "arrow", "alt-7"),
    c("tool.rect", "Rectangle", "rect", "alt-8"),
    c("tool.ellipse", "Ellipse", "circle", "alt-9"),
    c("tool.triangle", "Triangle", "triangle", "alt-0"),
    c("tool.finger", "Draw with the finger", "finger", ""),
    c("tool.draw", "Draw", "pen", "alt-d"),
    c("put.text", "Add text", "text", "alt-t"),
    c("put.sign", "Signature", "sign", "alt-s"),
    c("put.date", "Today's date", "date", ""),
    c("put.check", "Check mark", "check", ""),
    c("put.cross", "Cross", "x", ""),
    c("put.stamp", "Stamp", "stamp", ""),
    c("put.picture", "Picture", "image", ""),
    c("page.show", "Arrange pages", "pages", ""),
    c("page.left", "Rotate left", "left-turn", ""),
    c("page.right", "Rotate right", "right-turn", ""),
    c("page.blank", "Insert blank page", "blank", ""),
    c("page.insert", "Insert pages from a PDF", "insert", ""),
    c("page.extract", "Save pages as a new PDF", "extract", ""),
    c("page.note", "Copy pages for VibeNote", "note", ""),
    c("page.delete", "Delete pages", "trash", ""),
    c("veil.start", "Redact", "veil", ""),
    c("text.read", "Recognize text in scans", "scan", ""),
    c("seal.start", "Sign digitally", "seal", ""),
    c("send.start", "Send for signing", "send", ""),
    c("send.list", "Sent documents", "mail", ""),
    c("view.night", "Dark pages", "moon", ""),
    c("view.in", "Zoom in", "plus", "ctrl-+"),
    c("view.out", "Zoom out", "minus", "ctrl--"),
    c("view.whole", "Whole page", "fit", "ctrl-0"),
    c("view.wide", "Page width", "page", "ctrl-1"),
    c("view.real", "Actual size", "zoom", "ctrl-2"),
];

impl Command {
    pub fn name(&self) -> &'static str {
        t(self.title)
    }
}

pub fn find(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.id == id)
}

pub fn pressed(stroke: &Keystroke) -> String {
    let held = stroke.modifiers;
    let mut out = String::new();
    for (on, name) in [(held.control, "ctrl-"), (held.alt, "alt-"), (held.shift, "shift-"), (held.platform, "win-")] {
        if on {
            out.push_str(name);
        }
    }
    let key = match stroke.key.as_str() {
        "=" if held.control && !held.shift => "+",
        key => key,
    };
    out + key
}

pub fn match_keys(stroke: &Keystroke) -> Option<&'static str> {
    let name = pressed(stroke);
    let name = if name == "ctrl-shift-z" { "ctrl-y".into() } else { name };
    COMMANDS.iter().find(|command| command.keys == name).map(|command| command.id)
}

pub fn spell(keys: &str) -> String {
    if keys.is_empty() {
        return String::new();
    }
    let (held, last) = match keys.strip_suffix("--") {
        Some(front) => (front.split('-').collect::<Vec<_>>(), "-"),
        None => {
            let mut parts: Vec<&str> = keys.split('-').collect();
            let last = parts.pop().unwrap_or_default();
            (parts, last)
        }
    };
    let mut out = String::new();
    for part in held {
        out += match part {
            "ctrl" => t("Ctrl "),
            "alt" => t("Alt "),
            "shift" => t("Shift "),
            _ => "Win ",
        };
    }
    out + &match last {
        "tab" => "Tab".into(),
        "enter" => t("Enter").into(),
        "space" => t("Space").into(),
        "left" => "←".into(),
        "right" => "→".into(),
        "up" => "↑".into(),
        "down" => "↓".into(),
        "delete" => t("Del").into(),
        other => other.to_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_used_once() {
        let mut seen = std::collections::HashSet::new();
        for command in COMMANDS {
            assert!(command.keys.is_empty() || seen.insert(command.keys), "{}", command.keys);
            assert!(vibeview_lang::known(command.title), "{}", command.title);
            assert!(crate::assets::ICONS.iter().any(|(name, _)| *name == format!("icons/{}.svg", command.icon)), "{}", command.icon);
        }
    }

    #[test]
    fn spells_keys_for_people() {
        assert_eq!(spell("ctrl--"), "Ctrl -");
        assert_eq!(spell("ctrl-shift-tab"), "Ctrl Shift Tab");
        assert_eq!(spell("f2"), "F2");
    }
}
