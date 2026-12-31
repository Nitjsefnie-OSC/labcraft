//! The whole text of a value that holds others (notation 6.1), from the JSON that the trace gave (`docs/commands.md`, 5), as
//! the panel `Run` writes it (cli.md 6.7). In JSON `"5.0 V"` may be a number or a text, and the trace names the type of a
//! struct without its fields: each part is read against its type in the checked program ([`Types`]).

use std::borrow::Cow;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};

use labcraft_check::DeclaredLibrary;
use labcraft_trace::json::{Bad, Scanner};
use labcraft_trace::number::from_base64;
use labcraft_trace::text::{hex, quoted};
use labcraft_trace::value::{CUT, VALUE_DEPTH};
use labcraft_types::{Interner, LibraryId, MAX_NESTING, MAX_TEXT, NumberKind, Ty, TyId, TypeTable, Unit, error_text, parse_unit};

use crate::graph::{LONGEST_FIELD_PATH, MOST_DRAWN_FIELDS, definition};
use crate::short::{head_of, is_cut_mark, whole_complex};

/// The types of the wires of a drawing, by their texts, with those of all that their values hold. Not in the SVG.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Types {
    /// The place in `forms` of the type of each text; none that two types share.
    named: BTreeMap<String, u32>,
    forms: Vec<Form>,
}

/// What the text of a value takes from its type; a part is named by its place in [`Types::forms`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
enum Form {
    /// A type with no text in `Run` (a session, a function), one that an error left unknown, or one past the bounds of a drawing.
    #[default]
    Unknown,
    Bool,
    /// Its unit, `V`; nothing without one. A `duration` is a number of seconds.
    Number(String),
    /// Its unit, as a number.
    Complex(String),
    String,
    Bytes,
    Timestamp,
    Error,
    Array {
        element: u32,
        dimensions: u8,
    },
    /// Its name, none for a struct written in place or a waveform, and its fields in their declared order.
    Struct {
        name: Option<String>,
        fields: Vec<(String, u32)>,
    },
    /// The variants as the JSON names them, `Reading.Value`, each with what it holds.
    Enum(Vec<(String, Vec<u32>)>),
}

impl Types {
    /// The types of `wires`, each with its text, as a function of the library `own` sees them.
    pub(crate) fn of<'t>(
        types: &TypeTable,
        libraries: &[DeclaredLibrary],
        (own, names): (LibraryId, &Interner),
        wires: impl Iterator<Item = (&'t str, TyId)>,
    ) -> Types {
        let mut found = Forms::default();
        let mut named: BTreeMap<&str, Option<u32>> = BTreeMap::new();
        for (text, ty) in wires {
            let at = Some(found.at(ty));
            match named.entry(text) {
                Entry::Vacant(entry) => _ = entry.insert(at),
                Entry::Occupied(mut entry) if *entry.get() != at => _ = entry.insert(None),
                Entry::Occupied(_) => {}
            }
        }
        // Each type once, those that it holds after it: past the bound, the types left stay unknown.
        let mut next = 0;
        while let Some(&ty) = found.types.get(next) {
            if let Some(ty) = ty.filter(|_| found.forms.len() <= MOST_DRAWN_FIELDS) {
                let form = found.form(types, libraries, (own, names), ty).unwrap_or_default();
                if let Some(slot) = found.forms.get_mut(next) {
                    *slot = form;
                }
            }
            next += 1;
        }
        let named = named.into_iter().filter_map(|(text, at)| Some((text.to_owned(), at?))).collect();
        Types { named, forms: found.forms }
    }

    /// The text of `json`, a value of the type that `ty` writes; more than a tooltip shows of a long one, never all of it.
    /// None when a part of what is shown does not fit its type, or has one with no text: nothing says then which strings of
    /// the JSON are texts. None too for an error, whose JSON says where it was made.
    pub(crate) fn text(&self, json: &str, ty: &str) -> Option<String> {
        let at = *self.named.get(ty)?;
        if matches!(self.forms.get(at as usize), Some(Form::Error)) {
            return None;
        }
        let (writer, ended) = self.write(json, at);
        match ended {
            Ok(()) | Err(Stop::Full) => Some(writer.out),
            Err(Stop::Unfit) => None,
        }
    }

    /// As [`Types::text`], the text of the whole value: none for one that a tooltip shows a part of, or that the trace cut.
    pub(crate) fn whole_text(&self, json: &str, ty: &str) -> Option<String> {
        let (writer, ended) = self.write(json, *self.named.get(ty)?);
        (ended.is_ok() && !writer.cut && !writer.shortened).then_some(writer.out)
    }

    /// Writes `json`, a value of the type `at`, up to where it stops.
    fn write<'a>(&self, json: &'a str, at: u32) -> (Writer<'a, '_>, Result<(), Stop>) {
        let mut writer = Writer { types: self, json: Scanner::new(json, VALUE_DEPTH), out: String::new(), cut: false, shortened: false };
        let ended = writer.value(at).and_then(|()| Ok(writer.json.end()?));
        (writer, ended)
    }
}

/// The forms found so far, each with the type it is of; none for one that no type of the program gives.
#[derive(Default)]
struct Forms {
    places: HashMap<TyId, u32>,
    types: Vec<Option<TyId>>,
    forms: Vec<Form>,
}

impl Forms {
    fn push(&mut self, ty: Option<TyId>, form: Form) -> u32 {
        self.types.push(ty);
        self.forms.push(form);
        u32::try_from(self.forms.len() - 1).unwrap_or(u32::MAX)
    }

    fn at(&mut self, ty: TyId) -> u32 {
        if let Some(&at) = self.places.get(&ty) {
            return at;
        }
        let at = self.push(Some(ty), Form::Unknown);
        self.places.insert(ty, at);
        at
    }

    /// None for a type of too many parts, or with a name too long to show.
    fn form(&mut self, types: &TypeTable, libraries: &[DeclaredLibrary], (own, names): (LibraryId, &Interner), ty: TyId) -> Option<Form> {
        let unit_text = |unit: &Unit| unit.text().unwrap_or_default();
        Some(match types.get(definition(types, libraries, ty)) {
            Ty::Bool => Form::Bool,
            Ty::Number { kind: NumberKind::C64 | NumberKind::C128, unit } => Form::Complex(unit_text(unit)),
            Ty::Number { unit, .. } => Form::Number(unit_text(unit)),
            Ty::Duration => Form::Number(unit_text(&Unit::SECOND)),
            Ty::String => Form::String,
            Ty::Bytes => Form::Bytes,
            Ty::Timestamp => Form::Timestamp,
            Ty::ErrorValue => Form::Error,
            Ty::Array { element, dimensions } => Form::Array { element: self.at(*element), dimensions: *dimensions },
            Ty::Waveform(element) => {
                let element = self.at(*element);
                let t0 = self.push(None, Form::Timestamp);
                let dt = self.push(None, Form::Number(unit_text(&Unit::SECOND)));
                let samples = self.push(None, Form::Array { element, dimensions: 1 });
                Form::Struct { name: None, fields: vec![("t0".to_owned(), t0), ("dt".to_owned(), dt), ("samples".to_owned(), samples)] }
            }
            Ty::Struct(fields) if fields.len() <= MOST_DRAWN_FIELDS => {
                let name = matches!(types.get(ty), Ty::Named { .. }).then(|| types.display(ty, own, names));
                let field = |(field, ty): &(_, TyId)| Some((shown(names.resolve(*field))?, self.at(*ty)));
                Form::Struct { name, fields: fields.iter().map(field).collect::<Option<_>>()? }
            }
            Ty::Enum(variants) if variants.iter().map(|variant| 1 + variant.values.len()).sum::<usize>() <= MOST_DRAWN_FIELDS => {
                let mut found = Vec::with_capacity(variants.len());
                for variant in variants {
                    shown(names.resolve(variant.name))?;
                    let values = variant.values.iter().map(|value| self.at(*value)).collect();
                    found.push((types.variant_text(ty, variant.name, own, names), values));
                }
                Form::Enum(found)
            }
            _ => Form::Unknown,
        })
    }
}

fn shown(name: &str) -> Option<String> {
    (name.len() <= LONGEST_FIELD_PATH).then(|| name.to_owned())
}

/// Why a text ends before its value does.
enum Stop {
    /// It has more than a tooltip shows.
    Full,
    /// The value does not fit its type, or its type has no text.
    Unfit,
}

impl From<Bad> for Stop {
    fn from(_: Bad) -> Stop {
        Stop::Unfit
    }
}

/// Reads a value once, from its start, and stops where a tooltip is full. It recurses once per level of the JSON, of which the
/// scanner refuses more than a value of a trace has ([`VALUE_DEPTH`]).
struct Writer<'a, 't> {
    types: &'t Types,
    json: Scanner<'a>,
    out: String,
    /// The trace cut a part of what was read: what comes after it in an object may be missing.
    cut: bool,
    /// The trace gives a part of an array, a text or bytes, with their length.
    shortened: bool,
}

impl Writer<'_, '_> {
    fn push(&mut self, text: &str) -> Result<(), Stop> {
        self.out.push_str(text);
        // A code point has four bytes at most.
        if self.out.len() > MAX_TEXT * 4 { Err(Stop::Full) } else { Ok(()) }
    }

    fn value(&mut self, at: u32) -> Result<(), Stop> {
        let types = self.types;
        match types.forms.get(at as usize).ok_or(Stop::Unfit)? {
            Form::Array { element, dimensions } => self.array(*element, *dimensions, *dimensions > 1),
            Form::Struct { name, fields } => self.structure(name.as_deref(), fields),
            Form::Enum(variants) if self.json.ahead() == Some(b'{') => self.variant(variants),
            form => {
                let raw = self.json.value()?;
                if is_cut_mark(raw) {
                    self.cut = true;
                    return self.push(CUT);
                }
                self.shortened |= head_of(raw).is_some();
                self.push(&single(form, raw).ok_or(Stop::Unfit)?)
            }
        }
    }

    /// The rest of `{ "$cut": true }`, once its key is read.
    fn mark(&mut self, first: &mut bool) -> Result<(), Stop> {
        self.json.bool()?;
        if self.json.key(first)?.is_some() {
            return Err(Stop::Unfit);
        }
        self.cut = true;
        self.push(CUT)
    }

    /// An array, of `levels` dimensions from here; `rows` for one of a rectangular array, whose length `Run` gives otherwise.
    fn array(&mut self, element: u32, levels: u8, rows: bool) -> Result<(), Stop> {
        let mut first = true;
        let mut len = None;
        if self.json.ahead() == Some(b'{') {
            self.json.begin_object()?;
            match self.json.key(&mut first)?.as_deref() {
                Some("$cut") => return self.mark(&mut first),
                Some("$len") => {
                    len = Some(self.json.uint()?);
                    self.shortened = true;
                }
                _ => return Err(Stop::Unfit),
            }
            if self.json.key(&mut first)?.as_deref() != Some("$head") {
                return Err(Stop::Unfit);
            }
        }
        self.json.begin_array()?;
        self.push("[")?;
        let (mut first_element, mut read) = (true, 0_usize);
        while self.json.element(&mut first_element)? {
            if read > 0 {
                self.push(", ")?;
            }
            read += 1;
            if levels > 1 { self.array(element, levels - 1, rows)? } else { self.value(element)? }
        }
        if let Some(len) = len {
            self.push(&format!(", \u{2026} {len}{} in all", if rows { "" } else { " elements" }))?;
            if self.json.key(&mut first)?.is_some() {
                return Err(Stop::Unfit);
            }
        }
        self.push("]")
    }

    fn structure(&mut self, name: Option<&str>, fields: &[(String, u32)]) -> Result<(), Stop> {
        self.json.begin_object()?;
        let mut first = true;
        let mut key = self.json.key(&mut first)?;
        if key.as_deref() == Some("$cut") {
            return self.mark(&mut first);
        }
        if let Some(name) = name {
            self.push(name)?;
            self.push(" ")?;
        }
        self.push("{ ")?;
        let mut written = 0;
        for (index, (field, form)) in fields.iter().enumerate() {
            let Some(found) = key.as_deref() else { break };
            if index > 0 {
                self.push(", ")?;
            }
            if found == "$cut" {
                self.json.bool()?;
                self.cut = true;
                self.push("\"$cut\":true")?;
            } else if found == field {
                self.push(field)?;
                self.push(": ")?;
                self.value(*form)?;
            } else {
                return Err(Stop::Unfit);
            }
            written = index + 1;
            key = self.json.key(&mut first)?;
        }
        if key.is_some() || written < fields.len() && !self.cut {
            return Err(Stop::Unfit);
        }
        self.push(" }")
    }

    /// A variant that holds values, `{ "Reading.Value": ["230.0 V"] }`.
    fn variant(&mut self, variants: &[(String, Vec<u32>)]) -> Result<(), Stop> {
        self.json.begin_object()?;
        let mut first = true;
        let key = self.json.key(&mut first)?.ok_or(Stop::Unfit)?;
        if key == "$cut" {
            return self.mark(&mut first);
        }
        let (name, values) = variants.iter().find(|(name, values)| *name == key && !values.is_empty()).ok_or(Stop::Unfit)?;
        self.push(name)?;
        self.push("(")?;
        self.json.begin_array()?;
        let (mut first_value, mut read) = (true, 0);
        while self.json.element(&mut first_value)? {
            if read > 0 {
                self.push(", ")?;
            }
            self.value(*values.get(read).ok_or(Stop::Unfit)?)?;
            read += 1;
        }
        if self.json.key(&mut first)?.is_some() || read < values.len() && !self.cut {
            return Err(Stop::Unfit);
        }
        self.push(")")
    }
}

/// The text of `raw`, a value that holds no other of a type of its own; none when it does not fit its type.
fn single(form: &Form, raw: &str) -> Option<String> {
    let (len, whole) = head_of(raw).map_or((None, raw), |(len, head)| (Some(len), head.trim()));
    let cut_after = |text: String, what: &str| len.map_or_else(|| text.clone(), |len| format!("{text}\u{2026} {len} {what} in all"));
    match form {
        Form::Bool => matches!(raw, "true" | "false").then(|| raw.to_owned()),
        Form::Number(unit) => {
            let text = if raw.starts_with('"') { string(raw)? } else { Cow::Borrowed(raw) };
            let (digits, found) = text.split_once(' ').unwrap_or((&text, ""));
            (is_unit(found, unit) && digits.parse::<f64>().is_ok()).then(|| text.into_owned())
        }
        Form::Complex(unit) => whole_complex(raw).filter(|text| is_unit(text.split_once("i ").map_or("", |(_, found)| found), unit)),
        Form::String => Some(cut_after(quoted(&string(whole)?), "code points")),
        Form::Bytes => match members(whole)?.as_slice() {
            [(key, base64)] if key == "base64" => Some(cut_after(hex(&from_base64(&string(base64)?)?), "bytes")),
            _ => None,
        },
        Form::Timestamp => string(raw).filter(|text| text.contains('T') && text.ends_with('Z')).map(Cow::into_owned),
        Form::Error if raw == "null" => Some("none".to_owned()),
        Form::Error => error(raw),
        Form::Enum(variants) => {
            let text = string(raw)?;
            variants.iter().find(|(name, values)| *name == text && values.is_empty()).map(|(name, _)| name.clone())
        }
        Form::Unknown | Form::Array { .. } | Form::Struct { .. } => None,
    }
}

/// Whether `found` writes the unit of the name `unit`: the trace writes that of an input or an output as its type does (spec 3.3).
fn is_unit(found: &str, unit: &str) -> bool {
    let read = |text: &str| parse_unit(text, MAX_NESTING).ok();
    found == unit || (!found.is_empty() && !unit.is_empty() && read(found).is_some_and(|found| read(unit) == Some(found)))
}

fn string(raw: &str) -> Option<Cow<'_, str>> {
    Scanner::new(raw, VALUE_DEPTH).string().ok()
}

fn members(raw: &str) -> Option<Vec<(Cow<'_, str>, &str)>> {
    let mut scanner = Scanner::new(raw, VALUE_DEPTH);
    scanner.begin_object().ok()?;
    let (mut first, mut found) = (true, Vec::new());
    while let Some(key) = scanner.key(&mut first).ok()? {
        found.push((key, scanner.value().ok()?));
    }
    Some(found)
}

/// An error, then each one merged into it after `; `; none for one that the trace cut.
fn error(raw: &str) -> Option<String> {
    let members = members(raw)?;
    let member = |name: &str| members.iter().find(|(key, _)| key == name).map(|(_, value)| *value);
    if member("others_more").is_some() {
        return None;
    }
    let code = member("code")?;
    let code = if code.starts_with('"') { string(code)? } else { Cow::Borrowed(code) };
    let message = member("message")?;
    let message = string(head_of(message).map_or(message, |(_, head)| head.trim()))?;
    let mut text = error_text(&string(member("category")?)?, &code, &message);
    // Those merged have no others of their own.
    if let Some(others) = member("others") {
        let mut scanner = Scanner::new(others, VALUE_DEPTH);
        scanner.begin_array().ok()?;
        let mut first = true;
        while scanner.element(&mut first).ok()? {
            let other = scanner.value().ok()?;
            text.push_str("; ");
            text.push_str(&error(other)?);
        }
    }
    Some(text)
}
