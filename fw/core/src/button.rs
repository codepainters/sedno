//! Button timing. Fed with samples of the button state.

const LONG_PRESS_MS: u64 = 5000;
const DEBOUNCE_MS: u64 = 40;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ButtonEvent {
    /// Fires on release, unless the press became `Long`.
    Short,
    /// Fires while still held, once per press.
    Long,
}

#[derive(Default)]
pub struct Button {
    pressed_at: Option<u64>,
    long_fired: bool,
}

impl Button {
    pub fn update(&mut self, pressed: bool, now_ms: u64) -> Option<ButtonEvent> {
        match (pressed, self.pressed_at) {
            (true, None) => {
                self.pressed_at = Some(now_ms);
                self.long_fired = false;
                None
            }
            (true, Some(at)) if !self.long_fired && now_ms - at >= LONG_PRESS_MS => {
                self.long_fired = true;
                Some(ButtonEvent::Long)
            }
            (false, Some(at)) => {
                self.pressed_at = None;
                (!self.long_fired && now_ms - at >= DEBOUNCE_MS).then_some(ButtonEvent::Short)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_press_fires_once_at_5s() {
        let mut b = Button::default();
        assert_eq!(b.update(true, 0), None);
        assert_eq!(b.update(true, 4999), None);
        assert_eq!(b.update(true, 5000), Some(ButtonEvent::Long));
        assert_eq!(b.update(true, 9000), None);
        assert_eq!(b.update(false, 9020), None);
    }

    #[test]
    fn short_press_fires_on_release() {
        let mut b = Button::default();
        b.update(true, 0);
        assert_eq!(b.update(false, 200), Some(ButtonEvent::Short));
        assert_eq!(b.update(false, 220), None);
    }

    #[test]
    fn bounces_are_ignored() {
        let mut b = Button::default();
        b.update(true, 0);
        assert_eq!(b.update(false, 20), None);
    }
}
