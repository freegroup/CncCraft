//! The unit a document is shown and typed in. Everything is kept and worked out in mm; only what
//! a person sees and types is in the document's unit, chosen when the document is made and fixed
//! from then on (#40). So a formula's text means the same for as long as the document lives.
//!
//! The unit in use is set once per frame from the document, like the language for `t!`, so texts
//! and messages anywhere – also in the core – write lengths with [`len`] and feeds with [`feed`].

use std::cell::Cell;

/// The unit lengths are shown and typed in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Mm,
    Inch,
}

impl Unit {
    pub fn of(inches: bool) -> Unit {
        if inches {
            Unit::Inch
        } else {
            Unit::Mm
        }
    }

    /// How many mm one of this unit is.
    pub fn mm(self) -> f64 {
        match self {
            Unit::Mm => 1.0,
            Unit::Inch => 25.4,
        }
    }

    /// A length in mm as it is shown in this unit.
    pub fn shown(self, mm: f64) -> f64 {
        mm / self.mm()
    }

    /// A length typed in this unit, in mm.
    pub fn stored(self, shown: f64) -> f64 {
        shown * self.mm()
    }

    /// The label of a length: "mm" or "in".
    pub fn label(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::Inch => "in",
        }
    }

    /// The label of a feed: "mm/min" or "in/min".
    pub fn feed_label(self) -> &'static str {
        match self {
            Unit::Mm => "mm/min",
            Unit::Inch => "in/min",
        }
    }

    /// How many decimals a length is shown with at most: an inch is 25 times a mm.
    pub fn decimals(self) -> usize {
        match self {
            Unit::Mm => 3,
            Unit::Inch => 4,
        }
    }

    /// A length in mm as a number in this unit, without its label ("12.7", "0.5").
    pub fn num(self, mm: f64) -> String {
        plain(self.shown(mm), self.decimals())
    }

    /// A length in mm as it is written in this unit: "12.7 mm", "0.5 in".
    pub fn len(self, mm: f64) -> String {
        format!("{} {}", self.num(mm), self.label())
    }

    /// A length in mm as a number in this unit, rounded as it is shown (for a script's answer).
    pub fn rounded(self, mm: f64) -> f64 {
        let f = 10f64.powi(self.decimals() as i32);
        (self.shown(mm) * f).round() / f
    }

    /// A feed in mm/min as it is written in this unit: "1000 mm/min", "39.4 in/min".
    pub fn feed(self, mm_per_min: f64) -> String {
        format!("{} {}", plain(self.shown(mm_per_min), 1), self.feed_label())
    }
}

thread_local! {
    static CURRENT: Cell<Unit> = const { Cell::new(Unit::Mm) };
}

/// Use `unit` for what is shown from now on (the app sets the document's every frame).
pub fn set(unit: Unit) {
    CURRENT.with(|c| c.set(unit));
}

/// The unit in use.
pub fn current() -> Unit {
    CURRENT.with(|c| c.get())
}

/// `v` with at most `decimals` decimals and no zeros at the end: "12.7", "3", "-0.25".
pub fn plain(v: f64, decimals: usize) -> String {
    let mut s = format!("{:.*}", decimals, v);
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".into();
    }
    s
}

/// A length in mm as a number in the unit in use, without its label ("12.7", "0.5").
pub fn num(mm: f64) -> String {
    current().num(mm)
}

/// A length in mm as it is written in the unit in use: "12.7 mm", "0.5 in".
pub fn len(mm: f64) -> String {
    current().len(mm)
}

/// A feed in mm/min as it is written in the unit in use: "1000 mm/min", "39.4 in/min".
pub fn feed(mm_per_min: f64) -> String {
    current().feed(mm_per_min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_written_in_the_unit_in_use_without_trailing_zeros() {
        set(Unit::Mm);
        assert_eq!(len(12.5), "12.5 mm");
        assert_eq!(len(3.0), "3 mm");
        assert_eq!(feed(1000.0), "1000 mm/min");
        set(Unit::Inch);
        assert_eq!(len(25.4), "1 in");
        assert_eq!(len(12.7), "0.5 in");
        assert_eq!(len(3.0), "0.1181 in");
        assert_eq!(feed(1000.0), "39.4 in/min");
        assert_eq!(num(-0.00001), "0");
        set(Unit::Mm);
    }

    #[test]
    fn a_length_typed_in_inches_goes_back_and_forth_without_showing_a_rounding_error() {
        for typed in [1.0, 0.75, 1.0 / 3.0, 0.0625, 12.3456] {
            let mm = Unit::Inch.stored(typed);
            assert_eq!(plain(Unit::Inch.shown(mm), 4), plain(typed, 4), "{typed}");
        }
    }
}
