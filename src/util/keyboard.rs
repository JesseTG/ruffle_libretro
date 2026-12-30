use libretro::{KeyboardKey, KeyboardModifier, KeyboardModifiers};
use ruffle_core::events::{KeyDescriptor, KeyLocation, LogicalKey, NamedKey, PhysicalKey, TextControlCode};

// TODO: Write a proc_macro to simplify this
/// Assumes US layout
pub fn to_key_char(keycode: KeyboardKey, key_modifiers: KeyboardModifiers) -> Option<char> {
    use libretro::KeyboardKey::*;

    // Caps Lock inverts Shift, but only for letters. Their key codes are lowercase ASCII.
    let is_letter = u8::try_from(keycode.as_raw()).is_ok_and(|code| code.is_ascii_lowercase());
    let shift = key_modifiers.contains(KeyboardModifier::Shift)
        != (is_letter && key_modifiers.contains(KeyboardModifier::CapsLock));

    match (shift, keycode) {
        // Letters
        (true, A) => Some('A'),
        (_, A) => Some('a'),
        (true, B) => Some('B'),
        (_, B) => Some('b'),
        (true, C) => Some('C'),
        (_, C) => Some('c'),
        (true, D) => Some('D'),
        (_, D) => Some('d'),
        (true, E) => Some('E'),
        (_, E) => Some('e'),
        (true, F) => Some('F'),
        (_, F) => Some('f'),
        (true, G) => Some('G'),
        (_, G) => Some('g'),
        (true, H) => Some('H'),
        (_, H) => Some('h'),
        (true, I) => Some('I'),
        (_, I) => Some('i'),
        (true, J) => Some('J'),
        (_, J) => Some('j'),
        (true, K) => Some('K'),
        (_, K) => Some('k'),
        (true, L) => Some('L'),
        (_, L) => Some('l'),
        (true, M) => Some('M'),
        (_, M) => Some('m'),
        (true, N) => Some('N'),
        (_, N) => Some('n'),
        (true, O) => Some('O'),
        (_, O) => Some('o'),
        (true, P) => Some('P'),
        (_, P) => Some('p'),
        (true, Q) => Some('Q'),
        (_, Q) => Some('q'),
        (true, R) => Some('R'),
        (_, R) => Some('r'),
        (true, S) => Some('S'),
        (_, S) => Some('s'),
        (true, T) => Some('T'),
        (_, T) => Some('t'),
        (true, U) => Some('U'),
        (_, U) => Some('u'),
        (true, V) => Some('V'),
        (_, V) => Some('v'),
        (true, W) => Some('W'),
        (_, W) => Some('w'),
        (true, X) => Some('X'),
        (_, X) => Some('x'),
        (true, Y) => Some('Y'),
        (_, Y) => Some('y'),
        (true, Z) => Some('Z'),
        (_, Z) => Some('z'),

        // Numbers
        (true, Num1) => Some('!'),
        (_, Num1) => Some('1'),
        (true, Num2) => Some('@'),
        (_, Num2) => Some('2'),
        (true, Num3) => Some('#'),
        (_, Num3) => Some('3'),
        (true, Num4) => Some('$'),
        (_, Num4) => Some('4'),
        (true, Num5) => Some('%'),
        (_, Num5) => Some('5'),
        (true, Num6) => Some('^'),
        (_, Num6) => Some('6'),
        (true, Num7) => Some('&'),
        (_, Num7) => Some('7'),
        (true, Num8) => Some('*'),
        (_, Num8) => Some('8'),
        (true, Num9) => Some('('),
        (_, Num9) => Some('9'),
        (true, Num0) => Some(')'),
        (_, Num0) => Some('0'),

        // Punctuation, no Shift
        (_, Tab) => Some('\t'),
        (_, Return) => Some('\n'),
        (_, Space) => Some(' '),
        (_, Exclaim) => Some('!'),
        (_, QuoteDbl) => Some('"'),
        (_, Hash) => Some('#'),
        (_, Dollar) => Some('$'),
        (_, Ampersand) => Some('&'),
        (_, Quote) => Some('\''),
        (_, LeftParen) => Some('('),
        (_, RightParen) => Some(')'),
        (_, Asterisk) => Some('*'),
        (_, Plus) => Some('+'),
        (_, Colon) => Some(':'),
        (_, Less) => Some('<'),
        (_, Greater) => Some('>'),
        (_, Question) => Some('?'),
        (_, At) => Some('@'),
        (_, Caret) => Some('^'),
        (_, Underscore) => Some('_'),
        (_, LeftBrace) => Some('{'),
        (_, RightBrace) => Some('}'),
        (_, Tilde) => Some('~'),
        (_, Backspace) => Some('\x08'),
        (_, Euro) => Some('€'),

        // Punctuation with Shift
        (true, Comma) => Some('<'),
        (_, Comma) => Some(','),
        (true, Minus) => Some('_'),
        (_, Minus) => Some('-'),
        (true, Period) => Some('>'),
        (_, Period) => Some('.'),
        (true, Slash) => Some('?'),
        (_, Slash) => Some('/'),
        (true, Semicolon) => Some(':'),
        (_, Semicolon) => Some(';'),
        (true, Equals) => Some('+'),
        (_, Equals) => Some('='),
        (true, LeftBracket) => Some('{'),
        (_, LeftBracket) => Some('['),
        (true, Backslash) => Some('|'),
        (_, Backslash) => Some('\\'),
        (true, RightBracket) => Some('}'),
        (_, RightBracket) => Some(']'),
        (true, Backquote) => Some('~'),
        (_, Backquote) => Some('`'),

        // Numpad
        (_, Kp0) => Some('0'),
        (_, Kp1) => Some('1'),
        (_, Kp2) => Some('2'),
        (_, Kp3) => Some('3'),
        (_, Kp4) => Some('4'),
        (_, Kp5) => Some('5'),
        (_, Kp6) => Some('6'),
        (_, Kp7) => Some('7'),
        (_, Kp8) => Some('8'),
        (_, Kp9) => Some('9'),
        (_, KpPeriod) => Some('.'),
        (_, KpDivide) => Some('/'),
        (_, KpMultiply) => Some('*'),
        (_, KpMinus) => Some('-'),
        (_, KpPlus) => Some('+'),
        (_, KpEnter) => Some('\n'),
        (_, KpEquals) => Some('='),

        _ => None,
    }
}

/// Assumes US layout.
///
/// Ruffle pairs a key's KeyUp with its KeyDown by physical key and location.
pub fn to_key_descriptor(key: KeyboardKey, modifiers: KeyboardModifiers) -> KeyDescriptor {
    use KeyboardKey as K;
    use NamedKey as N;
    use PhysicalKey as P;

    // Symbol keys go to the US key that types them.
    let (physical_key, named_key) = match key {
        K::Backspace => (P::Backspace, Some(N::Backspace)),
        K::Tab => (P::Tab, Some(N::Tab)),
        K::Clear => (P::Unknown, Some(N::Clear)),
        K::Return => (P::Enter, Some(N::Enter)),
        K::Pause => (P::Pause, Some(N::Pause)),
        K::Escape => (P::Escape, Some(N::Escape)),
        K::Space => (P::Space, None),
        K::Exclaim | K::Num1 => (P::Digit1, None),
        K::At | K::Num2 => (P::Digit2, None),
        K::Hash | K::Num3 => (P::Digit3, None),
        K::Dollar | K::Num4 => (P::Digit4, None),
        K::Num5 => (P::Digit5, None),
        K::Caret | K::Num6 => (P::Digit6, None),
        K::Ampersand | K::Num7 => (P::Digit7, None),
        K::Asterisk | K::Num8 => (P::Digit8, None),
        K::LeftParen | K::Num9 => (P::Digit9, None),
        K::RightParen | K::Num0 => (P::Digit0, None),
        K::Quote | K::QuoteDbl => (P::Quote, None),
        K::Comma | K::Less => (P::Comma, None),
        K::Minus | K::Underscore => (P::Minus, None),
        K::Period | K::Greater => (P::Period, None),
        K::Slash | K::Question => (P::Slash, None),
        K::Semicolon | K::Colon => (P::Semicolon, None),
        K::Equals | K::Plus => (P::Equal, None),
        K::LeftBracket | K::LeftBrace => (P::BracketLeft, None),
        K::Backslash | K::Bar => (P::Backslash, None),
        K::RightBracket | K::RightBrace => (P::BracketRight, None),
        K::Backquote | K::Tilde => (P::Backquote, None),
        K::A => (P::KeyA, None),
        K::B => (P::KeyB, None),
        K::C => (P::KeyC, None),
        K::D => (P::KeyD, None),
        K::E => (P::KeyE, None),
        K::F => (P::KeyF, None),
        K::G => (P::KeyG, None),
        K::H => (P::KeyH, None),
        K::I => (P::KeyI, None),
        K::J => (P::KeyJ, None),
        K::K => (P::KeyK, None),
        K::L => (P::KeyL, None),
        K::M => (P::KeyM, None),
        K::N => (P::KeyN, None),
        K::O => (P::KeyO, None),
        K::P => (P::KeyP, None),
        K::Q => (P::KeyQ, None),
        K::R => (P::KeyR, None),
        K::S => (P::KeyS, None),
        K::T => (P::KeyT, None),
        K::U => (P::KeyU, None),
        K::V => (P::KeyV, None),
        K::W => (P::KeyW, None),
        K::X => (P::KeyX, None),
        K::Y => (P::KeyY, None),
        K::Z => (P::KeyZ, None),
        K::Delete => (P::Delete, Some(N::Delete)),

        K::Kp0 => (P::Numpad0, None),
        K::Kp1 => (P::Numpad1, None),
        K::Kp2 => (P::Numpad2, None),
        K::Kp3 => (P::Numpad3, None),
        K::Kp4 => (P::Numpad4, None),
        K::Kp5 => (P::Numpad5, None),
        K::Kp6 => (P::Numpad6, None),
        K::Kp7 => (P::Numpad7, None),
        K::Kp8 => (P::Numpad8, None),
        K::Kp9 => (P::Numpad9, None),
        K::KpPeriod => (P::NumpadDecimal, None),
        K::KpDivide => (P::NumpadDivide, None),
        K::KpMultiply => (P::NumpadMultiply, None),
        K::KpMinus => (P::NumpadSubtract, None),
        K::KpPlus => (P::NumpadAdd, None),
        K::KpEnter => (P::NumpadEnter, Some(N::Enter)),
        K::KpEquals => (P::Unknown, None),

        K::Up => (P::ArrowUp, Some(N::ArrowUp)),
        K::Down => (P::ArrowDown, Some(N::ArrowDown)),
        K::Right => (P::ArrowRight, Some(N::ArrowRight)),
        K::Left => (P::ArrowLeft, Some(N::ArrowLeft)),
        K::Insert => (P::Insert, Some(N::Insert)),
        K::Home => (P::Home, Some(N::Home)),
        K::End => (P::End, Some(N::End)),
        K::PageUp => (P::PageUp, Some(N::PageUp)),
        K::PageDown => (P::PageDown, Some(N::PageDown)),

        K::F1 => (P::F1, Some(N::F1)),
        K::F2 => (P::F2, Some(N::F2)),
        K::F3 => (P::F3, Some(N::F3)),
        K::F4 => (P::F4, Some(N::F4)),
        K::F5 => (P::F5, Some(N::F5)),
        K::F6 => (P::F6, Some(N::F6)),
        K::F7 => (P::F7, Some(N::F7)),
        K::F8 => (P::F8, Some(N::F8)),
        K::F9 => (P::F9, Some(N::F9)),
        K::F10 => (P::F10, Some(N::F10)),
        K::F11 => (P::F11, Some(N::F11)),
        K::F12 => (P::F12, Some(N::F12)),
        K::F13 => (P::F13, Some(N::F13)),
        K::F14 => (P::F14, Some(N::F14)),
        K::F15 => (P::F15, Some(N::F15)),

        K::NumLock => (P::NumLock, Some(N::NumLock)),
        K::CapsLock => (P::CapsLock, Some(N::CapsLock)),
        K::ScrollLock => (P::ScrollLock, Some(N::ScrollLock)),
        K::RightShift => (P::ShiftRight, Some(N::Shift)),
        K::LeftShift => (P::ShiftLeft, Some(N::Shift)),
        K::RightCtrl => (P::ControlRight, Some(N::Control)),
        K::LeftCtrl => (P::ControlLeft, Some(N::Control)),
        K::RightAlt => (P::AltRight, Some(N::Alt)),
        K::LeftAlt => (P::AltLeft, Some(N::Alt)),
        K::RightMeta | K::RightSuper => (P::SuperRight, Some(N::Super)),
        K::LeftMeta | K::LeftSuper => (P::SuperLeft, Some(N::Super)),

        K::Print => (P::PrintScreen, Some(N::PrintScreen)),
        K::Menu => (P::ContextMenu, Some(N::ContextMenu)),
        K::Undo => (P::Unknown, Some(N::Undo)),
        K::Oem102 => (P::IntlBackslash, None),
        _ => (P::Unknown, None),
    };

    let key_location = match key {
        K::Kp0
        | K::Kp1
        | K::Kp2
        | K::Kp3
        | K::Kp4
        | K::Kp5
        | K::Kp6
        | K::Kp7
        | K::Kp8
        | K::Kp9
        | K::KpPeriod
        | K::KpDivide
        | K::KpMultiply
        | K::KpMinus
        | K::KpPlus
        | K::KpEnter
        | K::KpEquals => KeyLocation::Numpad,
        K::LeftShift | K::LeftCtrl | K::LeftAlt | K::LeftMeta | K::LeftSuper => KeyLocation::Left,
        K::RightShift | K::RightCtrl | K::RightAlt | K::RightMeta | K::RightSuper => KeyLocation::Right,
        _ => KeyLocation::Standard,
    };

    let logical_key = match named_key {
        Some(named_key) => LogicalKey::Named(named_key),
        None => to_key_char(key, modifiers).map_or(LogicalKey::Unknown, LogicalKey::Character),
    };

    KeyDescriptor {
        physical_key,
        logical_key,
        key_location,
    }
}

/// What pressing `key` does in a text field besides typing, if anything.
///
/// Adapted from Ruffle's `winit_to_ruffle_text_control`.
pub fn to_text_control(key: KeyDescriptor, modifiers: KeyboardModifiers) -> Option<TextControlCode> {
    use KeyboardModifier::{Alt, Ctrl, Meta, Shift};
    use NamedKey as N;
    use PhysicalKey as P;
    use TextControlCode as T;

    let shift = modifiers.contains(Shift);
    let ctrl = modifiers.contains(Ctrl) || (cfg!(target_os = "macos") && modifiers.contains(Meta));

    if ctrl && !modifiers.contains(Alt) {
        // Ctrl+Alt is AltGr on Windows, which types a letter of its own in some layouts.
        match key.physical_key {
            P::KeyA => return Some(T::SelectAll),
            P::KeyC => return Some(T::Copy),
            P::KeyV => return Some(T::Paste),
            P::KeyX => return Some(T::Cut),
            _ => {}
        }
    }

    let LogicalKey::Named(key) = key.logical_key else {
        return None;
    };
    match (key, ctrl, shift) {
        (N::Enter, _, _) => Some(T::Enter),
        (N::Backspace, false, _) => Some(T::Backspace),
        (N::Backspace, true, _) => Some(T::BackspaceWord),
        (N::Delete, false, _) => Some(T::Delete),
        (N::Delete, true, _) => Some(T::DeleteWord),
        (N::ArrowLeft, false, false) => Some(T::MoveLeft),
        (N::ArrowLeft, true, false) => Some(T::MoveLeftWord),
        (N::ArrowLeft, false, true) => Some(T::SelectLeft),
        (N::ArrowLeft, true, true) => Some(T::SelectLeftWord),
        (N::ArrowRight, false, false) => Some(T::MoveRight),
        (N::ArrowRight, true, false) => Some(T::MoveRightWord),
        (N::ArrowRight, false, true) => Some(T::SelectRight),
        (N::ArrowRight, true, true) => Some(T::SelectRightWord),
        (N::Home, false, false) => Some(T::MoveLeftLine),
        (N::Home, true, false) => Some(T::MoveLeftDocument),
        (N::Home, false, true) => Some(T::SelectLeftLine),
        (N::Home, true, true) => Some(T::SelectLeftDocument),
        (N::End, false, false) => Some(T::MoveRightLine),
        (N::End, true, false) => Some(T::MoveRightDocument),
        (N::End, false, true) => Some(T::SelectRightLine),
        (N::End, true, true) => Some(T::SelectRightDocument),
        _ => None,
    }
}

/// The character that pressing `key` types, if any.
///
/// `character` is what the frontend says the key types, or 0 if it doesn't say.
pub fn to_typed_char(key: KeyDescriptor, character: u32, modifiers: KeyboardModifiers) -> Option<char> {
    use KeyboardModifier::{Alt, Ctrl, Meta};

    match key.logical_key {
        // Some RetroArch input drivers pass these keys' codes as characters.
        LogicalKey::Named(_) => None,
        // RetroArch never says on Windows, so assume a US layout.
        logical_key if character == 0 && !modifiers.intersects(Ctrl | Alt | Meta) => logical_key.character(),
        _ => char::from_u32(character).filter(|c| !c.is_control()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PhysicalKey as P;

    #[test]
    fn to_key_descriptor_maps_samples() {
        let none = KeyboardModifiers::empty();
        let cases = [
            (
                KeyboardKey::A,
                KeyboardModifier::Shift.into(),
                P::KeyA,
                LogicalKey::Character('A'),
                KeyLocation::Standard,
            ),
            (
                KeyboardKey::Kp1,
                none,
                P::Numpad1,
                LogicalKey::Character('1'),
                KeyLocation::Numpad,
            ),
            (
                KeyboardKey::RightShift,
                none,
                P::ShiftRight,
                LogicalKey::Named(NamedKey::Shift),
                KeyLocation::Right,
            ),
            (
                KeyboardKey::Return,
                none,
                P::Enter,
                LogicalKey::Named(NamedKey::Enter),
                KeyLocation::Standard,
            ),
        ];

        for (key, modifiers, physical_key, logical_key, key_location) in cases {
            let expected = KeyDescriptor {
                physical_key,
                logical_key,
                key_location,
            };
            assert_eq!(to_key_descriptor(key, modifiers), expected, "{key:?}");
        }
    }

    #[test]
    fn to_text_control_maps_samples() {
        use KeyboardKey as K;
        use KeyboardModifier::{Alt, CapsLock, Ctrl, Meta, NumLock, Shift};
        use TextControlCode as T;

        let none = KeyboardModifiers::empty();
        let cases = [
            (K::A, none, None),
            (K::A, Shift.into(), None),
            (K::A, Ctrl.into(), Some(T::SelectAll)),
            (K::A, Ctrl | Alt, None),
            (K::B, Ctrl.into(), None),
            (K::C, Ctrl | CapsLock, Some(T::Copy)),
            (K::V, Ctrl | NumLock, Some(T::Paste)),
            (K::V, Meta.into(), cfg!(target_os = "macos").then_some(T::Paste)),
            (K::X, Ctrl.into(), Some(T::Cut)),
            (K::Return, none, Some(T::Enter)),
            (K::Backspace, none, Some(T::Backspace)),
            (K::Backspace, Ctrl.into(), Some(T::BackspaceWord)),
            (K::Delete, none, Some(T::Delete)),
            (K::Delete, Ctrl.into(), Some(T::DeleteWord)),
            (K::Left, none, Some(T::MoveLeft)),
            (K::Left, Shift.into(), Some(T::SelectLeft)),
            (K::Right, Ctrl.into(), Some(T::MoveRightWord)),
            (K::Right, Ctrl | Shift, Some(T::SelectRightWord)),
            (K::Home, none, Some(T::MoveLeftLine)),
            (K::Home, Ctrl | Shift, Some(T::SelectLeftDocument)),
            (K::End, Shift.into(), Some(T::SelectRightLine)),
            (K::End, Ctrl.into(), Some(T::MoveRightDocument)),
            (K::Up, none, None),
        ];

        for (key, modifiers, expected) in cases {
            let control = to_text_control(to_key_descriptor(key, modifiers), modifiers);
            assert_eq!(control, expected, "{key:?} {modifiers:?}");
        }
    }

    #[test]
    fn to_typed_char_maps_samples() {
        use KeyboardKey as K;
        use KeyboardModifier::{CapsLock, Ctrl, NumLock, Shift};

        let none = KeyboardModifiers::empty();
        let cases = [
            // The frontend gives no character.
            (K::A, 0, none, Some('a')),
            (K::A, 0, Shift | NumLock, Some('A')),
            (K::A, 0, CapsLock.into(), Some('A')),
            (K::A, 0, Shift | CapsLock, Some('a')),
            (K::Num1, 0, CapsLock.into(), Some('1')),
            (K::Num1, 0, Shift | CapsLock, Some('!')),
            (K::A, 0, Ctrl.into(), None),
            (K::Up, 0, none, None),
            // The frontend gives a character.
            (K::Semicolon, 'ö'.into(), none, Some('ö')),
            (K::A, 1, Ctrl.into(), None),
            (K::LeftShift, K::LeftShift.as_raw(), none, None),
        ];

        for (key, character, modifiers, expected) in cases {
            let typed = to_typed_char(to_key_descriptor(key, modifiers), character, modifiers);
            assert_eq!(typed, expected, "{key:?} {character} {modifiers:?}");
        }
    }
}
