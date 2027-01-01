//! How a written type spells its units, where [`Unit`] would write them otherwise (spec 3.3, "Name of the result").

use std::sync::Arc;

use crate::limits::MAX_NESTING;
use crate::ty::NumberKind;
use crate::unit::{Unit, parse_unit};

/// The spelling of the units of a type that a signature writes: `mV/V`, whose unit is also that of `mm/m`. It goes beside the type, part by
/// part, and never says which type it is: two spellings of a unit stay one type. Only what differs from [`Unit`]'s own text is kept.
/// It can be as wide as the type, so it is shared and never copied: it has no `Clone`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Spelling {
    /// Of the number that the type is.
    unit: Option<Box<str>>,
    /// Those of the types it is made of, by their place in it ([`crate::Ty`]): the element of an array, a field of a struct.
    parts: Vec<(usize, Arc<Spelling>)>,
}

impl Spelling {
    /// That of a number of this unit, written `text`: none when it says nothing else than the unit does, when it is dimensionless, whose
    /// values have no unit after them, or when it does not read back, as a text that was cut.
    pub fn of_unit(text: &str, unit: &Unit) -> Option<Arc<Spelling>> {
        if *unit == Unit::ONE || unit.to_string() == text || parse_unit(text, MAX_NESTING).as_ref() != Ok(unit) {
            return None;
        }
        Some(Arc::new(Spelling { unit: Some(text.into()), parts: Vec::new() }))
    }

    /// That of a type made of others, given in their order: none when none of them has one.
    pub fn of_parts(parts: impl IntoIterator<Item = Option<Arc<Spelling>>>) -> Option<Arc<Spelling>> {
        let parts: Vec<_> = parts.into_iter().enumerate().filter_map(|(place, part)| Some((place, part?))).collect();
        (!parts.is_empty()).then(|| Arc::new(Spelling { unit: None, parts }))
    }

    pub fn unit(&self) -> Option<&str> {
        self.unit.as_deref()
    }

    pub fn part(&self, place: usize) -> Option<&Arc<Spelling>> {
        let found = self.parts.binary_search_by_key(&place, |(at, _)| *at).ok()?;
        self.parts.get(found).map(|(_, part)| part)
    }
}

/// The name that [`Unit`] gives the unit that `text` writes: `mm/m` for `mV/V`. None when it is not one.
pub fn named_unit(text: &str) -> Option<String> {
    parse_unit(text, MAX_NESTING).ok()?.text()
}

/// The text of a type, each unit under its own name: what two texts of one type have in common, however each spells its units.
pub fn with_named_units(ty: &str) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut rest = ty;
    while let Some((before, after)) = rest.split_once('[') {
        out.push_str(before);
        out.push('[');
        rest = after;
        let kind = before.rsplit(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or_default();
        if NumberKind::from_name(kind).is_some()
            && let Some((unit, after)) = after.split_once(']')
            && let Some(name) = named_unit(unit)
        {
            out.push_str(&name);
            out.push(']');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(text: &str) -> Unit {
        parse_unit(text, MAX_NESTING).unwrap()
    }

    #[test]
    fn a_unit_keeps_a_spelling_only_where_it_says_more() {
        let kept = |text: &str| Spelling::of_unit(text, &unit(text)).and_then(|spelling| spelling.unit().map(str::to_owned));
        for text in ["mV/V", "mV/s", "kW*h", "kg/(m*s)", "V*A"] {
            assert_eq!(kept(text).as_deref(), Some(text));
        }
        for same in ["V", "mV", "km/h", "V/V", "1"] {
            assert_eq!(kept(same), None, "{same}");
        }
        assert_eq!(Spelling::of_unit("mV/\u{2026}", &unit("mV/V")), None, "a text that was cut");
        assert_eq!(Spelling::of_unit("mV", &unit("V")), None, "the text of another unit");
    }

    #[test]
    fn the_units_of_a_type_take_their_names() {
        for (written, named) in [
            ("f64[mV/V]", "f64[mm/m]"),
            ("[f64[mV/V]; 2]", "[f64[mm/m]; 2]"),
            ("struct { a: f64[mV/V], b: [i32], c: c128[V*A] }", "struct { a: f64[mm/m], b: [i32], c: c128[W] }"),
            ("fn(f64[mV/V]) -> ([f64])", "fn(f64[mm/m]) -> ([f64])"),
            ("[psu.Reading]", "[psu.Reading]"),
            ("f64[mV/\u{2026}", "f64[mV/\u{2026}"),
        ] {
            assert_eq!(with_named_units(written), named);
        }
    }

    #[test]
    fn the_parts_are_found_by_their_place() {
        let ratio = Spelling::of_unit("mV/V", &unit("mV/V"));
        let whole = Spelling::of_parts([None, ratio.clone(), None, Spelling::of_parts([ratio])]).unwrap();
        assert_eq!(whole.unit(), None);
        assert_eq!(whole.part(0), None);
        assert_eq!(whole.part(1).and_then(|part| part.unit()), Some("mV/V"));
        assert_eq!(whole.part(3).and_then(|part| part.part(0)).and_then(|part| part.unit()), Some("mV/V"));
        assert_eq!(whole.part(4), None);
        assert_eq!(Spelling::of_parts([None, None]), None);
    }
}
