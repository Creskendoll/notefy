use super::{
    InstrumentProfile, BUILTIN_BASS_4_ID, BUILTIN_GUITAR_6_ID, BUILTIN_MANDOLIN_4_ID,
    BUILTIN_UKULELE_4_ID, MAX_INSTRUMENT_NAME_LEN, MAX_MAX_FRET, MAX_STRINGS, MAX_STRING_MIDI,
    MIN_MAX_FRET, MIN_STRINGS, MIN_STRING_MIDI,
};

/// Static built-in metadata, kept allocation-free for per-entry validation loops.
const BUILTIN_IDS: [&str; 4] = [
    BUILTIN_GUITAR_6_ID,
    BUILTIN_BASS_4_ID,
    BUILTIN_UKULELE_4_ID,
    BUILTIN_MANDOLIN_4_ID,
];
const BUILTIN_NAMES: [&str; 4] = [
    "Guitar (6-String Standard)",
    "Bass (4-String Standard)",
    "Ukulele (4-String Standard)",
    "Mandolin (4-Course Standard)",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstrumentEntry {
    pub id: String,
    pub profile: InstrumentProfile,
    pub is_builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstrumentError {
    EmptyName,
    NameTooLong {
        max: usize,
    },
    DuplicateName(String),
    InvalidStringCount {
        count: usize,
        min: usize,
        max: usize,
    },
    InvalidMidiNote {
        string_idx: usize,
        midi: u8,
    },
    InvalidMaxFret {
        max_fret: u8,
        min: u8,
        max: u8,
    },
    BuiltinReadOnly(String),
    NotFound(String),
}

impl std::fmt::Display for InstrumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyName => write!(f, "instrument name cannot be empty"),
            Self::NameTooLong { max } => write!(f, "instrument name exceeds {max} characters"),
            Self::DuplicateName(name) => write!(f, "instrument name {name:?} already exists"),
            Self::InvalidStringCount { count, min, max } => {
                write!(f, "string count {count} is outside {min}..={max}")
            }
            Self::InvalidMidiNote { string_idx, midi } => {
                write!(
                    f,
                    "string {} MIDI note {midi} is outside 21..=108",
                    string_idx + 1
                )
            }
            Self::InvalidMaxFret { max_fret, min, max } => {
                write!(f, "maximum fret {max_fret} is outside {min}..={max}")
            }
            Self::BuiltinReadOnly(id) => write!(f, "built-in instrument {id:?} is read-only"),
            Self::NotFound(id) => write!(f, "instrument {id:?} was not found"),
        }
    }
}

impl std::error::Error for InstrumentError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstrumentAction {
    Select {
        id: String,
    },
    SaveAsNew {
        name: String,
        strings: Vec<u8>,
        max_fret: u8,
    },
    UpdateCustom {
        id: String,
        strings: Vec<u8>,
        max_fret: u8,
    },
    RenameCustom {
        id: String,
        new_name: String,
    },
    DeleteCustom {
        id: String,
    },
    EditWorking {
        strings: Vec<u8>,
        max_fret: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstrumentLibrary {
    custom: Vec<InstrumentEntry>,
    active_id: String,
    next_custom_seq: u64,
}

impl InstrumentLibrary {
    pub fn builtin_entries() -> Vec<InstrumentEntry> {
        [
            (BUILTIN_GUITAR_6_ID, InstrumentProfile::guitar_6_standard()),
            (BUILTIN_BASS_4_ID, InstrumentProfile::bass_4_standard()),
            (
                BUILTIN_UKULELE_4_ID,
                InstrumentProfile::ukulele_4_standard(),
            ),
            (
                BUILTIN_MANDOLIN_4_ID,
                InstrumentProfile::mandolin_4_standard(),
            ),
        ]
        .into_iter()
        .map(|(id, profile)| InstrumentEntry {
            id: id.to_owned(),
            profile,
            is_builtin: true,
        })
        .collect()
    }

    pub fn new() -> Self {
        Self {
            custom: Vec::new(),
            active_id: BUILTIN_GUITAR_6_ID.to_owned(),
            next_custom_seq: 1,
        }
    }

    pub fn all_entries(&self) -> Vec<InstrumentEntry> {
        let mut entries = Self::builtin_entries();
        entries.extend(self.custom.iter().cloned());
        entries
    }

    pub fn custom_entries(&self) -> &[InstrumentEntry] {
        &self.custom
    }

    pub fn active_id(&self) -> &str {
        &self.active_id
    }

    pub fn find(&self, id: &str) -> Option<InstrumentEntry> {
        if let Some(profile) = builtin_profile(id) {
            return Some(InstrumentEntry {
                id: id.to_owned(),
                profile,
                is_builtin: true,
            });
        }
        self.custom.iter().find(|entry| entry.id == id).cloned()
    }

    fn contains_id(&self, id: &str) -> bool {
        builtin_id_exists(id) || self.custom.iter().any(|entry| entry.id == id)
    }

    pub fn active_entry(&self) -> InstrumentEntry {
        self.find(&self.active_id)
            .unwrap_or_else(|| InstrumentEntry {
                id: BUILTIN_GUITAR_6_ID.to_owned(),
                profile: InstrumentProfile::guitar_6_standard(),
                is_builtin: true,
            })
    }

    pub fn select(&mut self, id: &str) -> Result<InstrumentEntry, InstrumentError> {
        let entry = self
            .find(id)
            .ok_or_else(|| InstrumentError::NotFound(id.to_owned()))?;
        self.active_id = entry.id.clone();
        Ok(entry)
    }

    pub fn save_new(
        &mut self,
        name: &str,
        strings: Vec<u8>,
        max_fret: u8,
    ) -> Result<InstrumentEntry, InstrumentError> {
        let name = name.trim();
        validate_instrument(name, &strings, max_fret)?;
        self.ensure_unique_name(name, None)?;
        loop {
            let id = format!("custom:{}", self.next_custom_seq);
            self.next_custom_seq = self.next_custom_seq.wrapping_add(1);
            if !self.contains_id(&id) {
                let entry = InstrumentEntry {
                    id,
                    profile: InstrumentProfile::from_strings(name.to_owned(), strings, max_fret),
                    is_builtin: false,
                };
                self.active_id = entry.id.clone();
                self.custom.push(entry.clone());
                return Ok(entry);
            }
        }
    }

    /// Insert an externally persisted custom entry, keeping its id.
    /// Returns false when the entry is invalid, built-in, or collides with an existing one.
    pub fn insert_custom(&mut self, entry: InstrumentEntry) -> bool {
        if entry.is_builtin
            || self.contains_id(&entry.id)
            || validate_instrument(
                &entry.profile.name,
                &entry.profile.strings,
                entry.profile.max_fret,
            )
            .is_err()
            || self.ensure_unique_name(&entry.profile.name, None).is_err()
        {
            return false;
        }
        if let Some(suffix) = entry
            .id
            .strip_prefix("custom:")
            .and_then(|s| s.parse::<u64>().ok())
        {
            self.next_custom_seq = self.next_custom_seq.max(suffix.saturating_add(1));
        }
        self.custom.push(entry);
        true
    }

    pub fn update_custom(
        &mut self,
        id: &str,
        strings: Vec<u8>,
        max_fret: u8,
    ) -> Result<InstrumentEntry, InstrumentError> {
        if is_builtin_id(id) {
            return Err(InstrumentError::BuiltinReadOnly(id.to_owned()));
        }
        let index = self
            .custom
            .iter()
            .position(|entry| entry.id == id)
            .ok_or_else(|| InstrumentError::NotFound(id.to_owned()))?;
        let name = self.custom[index].profile.name.clone();
        validate_instrument(&name, &strings, max_fret)?;
        self.custom[index].profile = InstrumentProfile::from_strings(name, strings, max_fret);
        Ok(self.custom[index].clone())
    }

    pub fn rename_custom(
        &mut self,
        id: &str,
        new_name: &str,
    ) -> Result<InstrumentEntry, InstrumentError> {
        if is_builtin_id(id) {
            return Err(InstrumentError::BuiltinReadOnly(id.to_owned()));
        }
        let index = self
            .custom
            .iter()
            .position(|entry| entry.id == id)
            .ok_or_else(|| InstrumentError::NotFound(id.to_owned()))?;
        let name = new_name.trim();
        validate_name(name)?;
        self.ensure_unique_name(name, Some(id))?;
        self.custom[index].profile.name = name.to_owned();
        Ok(self.custom[index].clone())
    }

    pub fn delete_custom(&mut self, id: &str) -> Result<(), InstrumentError> {
        if is_builtin_id(id) {
            return Err(InstrumentError::BuiltinReadOnly(id.to_owned()));
        }
        let index = self
            .custom
            .iter()
            .position(|entry| entry.id == id)
            .ok_or_else(|| InstrumentError::NotFound(id.to_owned()))?;
        self.custom.remove(index);
        if self.active_id == id {
            self.active_id = BUILTIN_GUITAR_6_ID.to_owned();
        }
        Ok(())
    }

    pub fn to_json(&self) -> String {
        let mut output = format!(
            "{{\"version\":1,\"active_id\":{},\"custom\":[",
            escape_json_string(&self.active_id)
        );
        for (index, entry) in self.custom.iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            output.push_str(&format!(
                "{{\"id\":{},\"name\":{},\"strings\":[{}],\"max_fret\":{}}}",
                escape_json_string(&entry.id),
                escape_json_string(&entry.profile.name),
                entry
                    .profile
                    .strings
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
                entry.profile.max_fret
            ));
        }
        output.push_str("]}");
        output
    }

    pub fn from_json_lossy(input: &str) -> Self {
        let Ok(JsonValue::Object(root)) = JsonParser::new(input).parse() else {
            return Self::new();
        };
        if object_u64(&root, "version") != Some(1) {
            return Self::new();
        }

        let mut library = Self::new();
        if let Some(JsonValue::Array(items)) = object_value(&root, "custom") {
            for value in items {
                let JsonValue::Object(fields) = value else {
                    continue;
                };
                let (Some(id), Some(name), Some(strings), Some(max_fret)) = (
                    object_string(fields, "id"),
                    object_string(fields, "name"),
                    object_u8_array(fields, "strings"),
                    object_u8(fields, "max_fret"),
                ) else {
                    continue;
                };
                let name = name.trim().to_owned();
                if id.is_empty()
                    || id.starts_with("builtin:")
                    || library.contains_id(&id)
                    || validate_instrument(&name, &strings, max_fret).is_err()
                    || library.ensure_unique_name(&name, None).is_err()
                {
                    continue;
                }
                if let Some(suffix) = id
                    .strip_prefix("custom:")
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    library.next_custom_seq = library.next_custom_seq.max(suffix.saturating_add(1));
                }
                library.custom.push(InstrumentEntry {
                    id,
                    profile: InstrumentProfile::from_strings(name, strings, max_fret),
                    is_builtin: false,
                });
            }
        }
        if let Some(active_id) = object_string(&root, "active_id") {
            if library.contains_id(&active_id) {
                library.active_id = active_id;
            }
        }
        library
    }

    fn ensure_unique_name(
        &self,
        name: &str,
        excluding_id: Option<&str>,
    ) -> Result<(), InstrumentError> {
        let normalized = name.trim().to_lowercase();
        let duplicate = BUILTIN_IDS
            .iter()
            .zip(BUILTIN_NAMES)
            .any(|(id, name)| Some(*id) != excluding_id && name_matches(name, &normalized))
            || self.custom.iter().any(|entry| {
                Some(entry.id.as_str()) != excluding_id
                    && name_matches(&entry.profile.name, &normalized)
            });
        if duplicate {
            Err(InstrumentError::DuplicateName(name.trim().to_owned()))
        } else {
            Ok(())
        }
    }
}

impl Default for InstrumentLibrary {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveInstrumentSnapshot {
    pub id: String,
    pub name: String,
    pub strings: Vec<u8>,
    pub max_fret: u8,
}

impl ActiveInstrumentSnapshot {
    pub fn from_entry(entry: &InstrumentEntry) -> Self {
        Self {
            id: entry.id.clone(),
            name: entry.profile.name.clone(),
            strings: entry.profile.strings.clone(),
            max_fret: entry.profile.max_fret,
        }
    }

    pub fn to_profile(&self) -> InstrumentProfile {
        InstrumentProfile::from_strings(self.name.clone(), self.strings.clone(), self.max_fret)
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"version\":1,\"id\":{},\"name\":{},\"strings\":[{}],\"max_fret\":{}}}",
            escape_json_string(&self.id),
            escape_json_string(&self.name),
            self.strings
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(","),
            self.max_fret
        )
    }

    pub fn from_json(input: &str) -> Option<Self> {
        let JsonValue::Object(fields) = JsonParser::new(input).parse().ok()? else {
            return None;
        };
        if object_u64(&fields, "version") != Some(1) {
            return None;
        }
        let snapshot = Self {
            id: object_string(&fields, "id")?,
            name: object_string(&fields, "name")?.trim().to_owned(),
            strings: object_u8_array(&fields, "strings")?,
            max_fret: object_u8(&fields, "max_fret")?,
        };
        if snapshot.id.is_empty()
            || validate_instrument(&snapshot.name, &snapshot.strings, snapshot.max_fret).is_err()
        {
            return None;
        }
        Some(snapshot)
    }
}

fn validate_instrument(name: &str, strings: &[u8], max_fret: u8) -> Result<(), InstrumentError> {
    validate_name(name)?;
    if !(MIN_STRINGS..=MAX_STRINGS).contains(&strings.len()) {
        return Err(InstrumentError::InvalidStringCount {
            count: strings.len(),
            min: MIN_STRINGS,
            max: MAX_STRINGS,
        });
    }
    if let Some((string_idx, &midi)) = strings
        .iter()
        .enumerate()
        .find(|(_, midi)| !(MIN_STRING_MIDI..=MAX_STRING_MIDI).contains(midi))
    {
        return Err(InstrumentError::InvalidMidiNote { string_idx, midi });
    }
    if !(MIN_MAX_FRET..=MAX_MAX_FRET).contains(&max_fret) {
        return Err(InstrumentError::InvalidMaxFret {
            max_fret,
            min: MIN_MAX_FRET,
            max: MAX_MAX_FRET,
        });
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<(), InstrumentError> {
    let chars = name.chars().count();
    if chars == 0 {
        Err(InstrumentError::EmptyName)
    } else if chars > MAX_INSTRUMENT_NAME_LEN {
        Err(InstrumentError::NameTooLong {
            max: MAX_INSTRUMENT_NAME_LEN,
        })
    } else {
        Ok(())
    }
}

fn is_builtin_id(id: &str) -> bool {
    id.starts_with("builtin:")
}

fn builtin_id_exists(id: &str) -> bool {
    BUILTIN_IDS.contains(&id)
}

fn builtin_profile(id: &str) -> Option<InstrumentProfile> {
    Some(match id {
        BUILTIN_GUITAR_6_ID => InstrumentProfile::guitar_6_standard(),
        BUILTIN_BASS_4_ID => InstrumentProfile::bass_4_standard(),
        BUILTIN_UKULELE_4_ID => InstrumentProfile::ukulele_4_standard(),
        BUILTIN_MANDOLIN_4_ID => InstrumentProfile::mandolin_4_standard(),
        _ => return None,
    })
}

/// Case-insensitive name match with no allocation for ASCII names.
fn name_matches(stored: &str, needle_lower: &str) -> bool {
    let stored = stored.trim();
    if stored.is_ascii() && needle_lower.is_ascii() {
        stored.eq_ignore_ascii_case(needle_lower)
    } else {
        stored.to_lowercase() == needle_lower
    }
}

fn object_value<'a>(fields: &'a [(String, JsonValue)], key: &str) -> Option<&'a JsonValue> {
    fields
        .iter()
        .rev()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn object_string(fields: &[(String, JsonValue)], key: &str) -> Option<String> {
    match object_value(fields, key)? {
        JsonValue::String(value) => Some(value.clone()),
        _ => None,
    }
}

fn object_u64(fields: &[(String, JsonValue)], key: &str) -> Option<u64> {
    match object_value(fields, key)? {
        JsonValue::Number(number) => number.parse().ok(),
        _ => None,
    }
}

fn object_u8(fields: &[(String, JsonValue)], key: &str) -> Option<u8> {
    u8::try_from(object_u64(fields, key)?).ok()
}

fn object_u8_array(fields: &[(String, JsonValue)], key: &str) -> Option<Vec<u8>> {
    match object_value(fields, key)? {
        JsonValue::Array(values) => values
            .iter()
            .map(|value| match value {
                JsonValue::Number(number) => number.parse::<u8>().ok(),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn escape_json_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 2);
    escaped.push('"');
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            ch if ch <= '\u{1f}' => {
                escaped.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => escaped.push(ch),
        }
    }
    escaped.push('"');
    escaped
}

#[derive(Debug)]
enum JsonValue {
    Null,
    Bool,
    Number(String),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

struct JsonParser<'a> {
    input: &'a [u8],
    position: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input: input.as_bytes(),
            position: 0,
        }
    }

    fn parse(mut self) -> Result<JsonValue, ()> {
        let value = self.parse_value(0)?;
        self.skip_whitespace();
        if self.position == self.input.len() {
            Ok(value)
        } else {
            Err(())
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, ()> {
        if depth > 128 {
            return Err(());
        }
        self.skip_whitespace();
        match self.peek() {
            Some(b'n') => {
                self.consume_literal(b"null")?;
                Ok(JsonValue::Null)
            }
            Some(b't') => {
                self.consume_literal(b"true")?;
                Ok(JsonValue::Bool)
            }
            Some(b'f') => {
                self.consume_literal(b"false")?;
                Ok(JsonValue::Bool)
            }
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'-' | b'0'..=b'9') => self.parse_number().map(JsonValue::Number),
            _ => Err(()),
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, ()> {
        self.position += 1;
        self.skip_whitespace();
        let mut values = Vec::new();
        if self.consume_if(b']') {
            return Ok(JsonValue::Array(values));
        }
        loop {
            values.push(self.parse_value(depth)?);
            self.skip_whitespace();
            if self.consume_if(b']') {
                return Ok(JsonValue::Array(values));
            }
            self.expect(b',')?;
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, ()> {
        self.position += 1;
        self.skip_whitespace();
        let mut fields = Vec::new();
        if self.consume_if(b'}') {
            return Ok(JsonValue::Object(fields));
        }
        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.skip_whitespace();
            self.expect(b':')?;
            fields.push((key, self.parse_value(depth)?));
            self.skip_whitespace();
            if self.consume_if(b'}') {
                return Ok(JsonValue::Object(fields));
            }
            self.expect(b',')?;
        }
    }

    fn parse_string(&mut self) -> Result<String, ()> {
        self.expect(b'"')?;
        let mut output = String::new();
        let mut segment_start = self.position;
        loop {
            let byte = *self.input.get(self.position).ok_or(())?;
            match byte {
                b'"' => {
                    self.push_utf8_segment(&mut output, segment_start, self.position)?;
                    self.position += 1;
                    return Ok(output);
                }
                b'\\' => {
                    self.push_utf8_segment(&mut output, segment_start, self.position)?;
                    self.position += 1;
                    let escaped = *self.input.get(self.position).ok_or(())?;
                    self.position += 1;
                    match escaped {
                        b'"' => output.push('"'),
                        b'\\' => output.push('\\'),
                        b'/' => output.push('/'),
                        b'b' => output.push('\u{8}'),
                        b'f' => output.push('\u{c}'),
                        b'n' => output.push('\n'),
                        b'r' => output.push('\r'),
                        b't' => output.push('\t'),
                        b'u' => output.push(self.parse_unicode_escape()?),
                        _ => return Err(()),
                    }
                    segment_start = self.position;
                }
                0..=0x1f => return Err(()),
                _ => self.position += 1,
            }
        }
    }

    fn parse_unicode_escape(&mut self) -> Result<char, ()> {
        let first = self.parse_hex_quad()?;
        let scalar = match first {
            0xd800..=0xdbff => {
                if self.input.get(self.position..self.position + 2) != Some(b"\\u") {
                    return Err(());
                }
                self.position += 2;
                let second = self.parse_hex_quad()?;
                if !(0xdc00..=0xdfff).contains(&second) {
                    return Err(());
                }
                0x10000 + (((first - 0xd800) as u32) << 10) + (second - 0xdc00) as u32
            }
            0xdc00..=0xdfff => return Err(()),
            value => value as u32,
        };
        char::from_u32(scalar).ok_or(())
    }

    fn parse_hex_quad(&mut self) -> Result<u16, ()> {
        let mut value = 0u16;
        for _ in 0..4 {
            let byte = *self.input.get(self.position).ok_or(())?;
            self.position += 1;
            value = (value << 4)
                | match byte {
                    b'0'..=b'9' => (byte - b'0') as u16,
                    b'a'..=b'f' => (byte - b'a' + 10) as u16,
                    b'A'..=b'F' => (byte - b'A' + 10) as u16,
                    _ => return Err(()),
                };
        }
        Ok(value)
    }

    fn push_utf8_segment(&self, output: &mut String, start: usize, end: usize) -> Result<(), ()> {
        output
            .push_str(std::str::from_utf8(self.input.get(start..end).ok_or(())?).map_err(|_| ())?);
        Ok(())
    }

    fn parse_number(&mut self) -> Result<String, ()> {
        let start = self.position;
        self.consume_if(b'-');
        match self.peek() {
            Some(b'0') => {
                self.position += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(());
                }
            }
            Some(b'1'..=b'9') => {
                self.position += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.position += 1;
                }
            }
            _ => return Err(()),
        }
        if self.consume_if(b'.') {
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(());
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.position += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.position += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.position += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(());
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.position += 1;
            }
        }
        std::str::from_utf8(self.input.get(start..self.position).ok_or(())?)
            .map(str::to_owned)
            .map_err(|_| ())
    }

    fn consume_literal(&mut self, literal: &[u8]) -> Result<(), ()> {
        if self.input.get(self.position..self.position + literal.len()) == Some(literal) {
            self.position += literal.len();
            Ok(())
        } else {
            Err(())
        }
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.position += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), ()> {
        if self.consume_if(byte) {
            Ok(())
        } else {
            Err(())
        }
    }

    fn consume_if(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.position).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_crud_and_builtin_protection() {
        let mut library = InstrumentLibrary::new();
        assert_eq!(library.all_entries().len(), 4);
        let entry = library
            .save_new(" Drop D ", vec![64, 59, 55, 50, 45, 38], 24)
            .unwrap();
        assert_eq!(entry.id, "custom:1");
        assert_eq!(entry.profile.name, "Drop D");
        assert_eq!(library.active_id(), "custom:1");
        assert_eq!(
            library
                .update_custom(&entry.id, vec![64, 59, 55, 50, 45, 36], 24)
                .unwrap()
                .profile
                .strings,
            [64, 59, 55, 50, 45, 36]
        );
        assert_eq!(
            library
                .rename_custom(&entry.id, "Drop C")
                .unwrap()
                .profile
                .name,
            "Drop C"
        );
        for result in [
            library
                .update_custom(BUILTIN_GUITAR_6_ID, vec![40], 24)
                .map(|_| ()),
            library
                .rename_custom(BUILTIN_GUITAR_6_ID, "Changed")
                .map(|_| ()),
            library.delete_custom(BUILTIN_GUITAR_6_ID),
        ] {
            assert!(matches!(result, Err(InstrumentError::BuiltinReadOnly(_))));
        }
        library.delete_custom(&entry.id).unwrap();
        assert_eq!(library.active_id(), BUILTIN_GUITAR_6_ID);
        assert!(library.find(&entry.id).is_none());
    }

    #[test]
    fn library_validation_rejects_bad_inputs() {
        let mut library = InstrumentLibrary::new();
        assert_eq!(
            library.save_new(" ", vec![40], 24),
            Err(InstrumentError::EmptyName)
        );
        assert_eq!(
            library.save_new(&"x".repeat(65), vec![40], 24),
            Err(InstrumentError::NameTooLong {
                max: MAX_INSTRUMENT_NAME_LEN
            })
        );
        assert!(matches!(
            library.save_new("GUITAR (6-STRING STANDARD)", vec![40], 24),
            Err(InstrumentError::DuplicateName(_))
        ));
        assert!(matches!(
            library.save_new("Empty", Vec::new(), 24),
            Err(InstrumentError::InvalidStringCount { .. })
        ));
        assert!(matches!(
            library.save_new("Too many", vec![40; 13], 24),
            Err(InstrumentError::InvalidStringCount { .. })
        ));
        assert!(matches!(
            library.save_new("Too low", vec![20], 24),
            Err(InstrumentError::InvalidMidiNote { .. })
        ));
        assert!(matches!(
            library.save_new("Too high", vec![109], 24),
            Err(InstrumentError::InvalidMidiNote { .. })
        ));
        assert!(matches!(
            library.save_new("Too few frets", vec![40], 0),
            Err(InstrumentError::InvalidMaxFret { .. })
        ));
        assert!(matches!(
            library.save_new("Too many frets", vec![40], 37),
            Err(InstrumentError::InvalidMaxFret { .. })
        ));
        assert!(library.custom_entries().is_empty());
    }

    #[test]
    fn library_json_roundtrip_with_escapes() {
        let mut library = InstrumentLibrary::new();
        library
            .save_new(
                "Guitar \"Drop C#\" \\ Test\nline",
                vec![64, 59, 55, 50, 45, 36],
                24,
            )
            .unwrap();
        let second = library.save_new("Second", vec![60, 55, 50], 20).unwrap();
        library.select(&second.id).unwrap();

        let json = library.to_json();
        assert!(json.contains("\"version\":1"));
        assert_eq!(InstrumentLibrary::from_json_lossy(&json), library);
    }

    #[test]
    fn library_json_lossy_handles_corrupt_and_partial_entries() {
        for input in ["", "{", "[]", "{\"version\":2}", "{\"version\":1"] {
            let library = InstrumentLibrary::from_json_lossy(input);
            assert_eq!(library.all_entries().len(), 4);
            assert_eq!(library.active_id(), BUILTIN_GUITAR_6_ID);
        }
        let input = r#"{
            "version":1,
            "active_id":"custom:2",
            "extra":true,
            "custom":[
                {"id":"custom:1","name":"Invalid","strings":[],"max_fret":24},
                {"id":"custom:2","name":"Valid \u0041","strings":[40,45],"max_fret":24},
                {"id":"builtin:fake","name":"Fake","strings":[40],"max_fret":24},
                {"id":"custom:2","name":"Duplicate ID","strings":[40],"max_fret":24},
                {"id":"custom:3","name":"guitar (6-string standard)","strings":[40],"max_fret":24}
            ]
        }"#;
        let mut library = InstrumentLibrary::from_json_lossy(input);
        assert_eq!(library.custom_entries().len(), 1);
        assert_eq!(library.custom_entries()[0].profile.name, "Valid A");
        assert_eq!(library.active_id(), "custom:2");
        assert_eq!(
            library.save_new("Next", vec![40], 24).unwrap().id,
            "custom:3"
        );
    }

    #[test]
    fn active_snapshot_json_roundtrip() {
        let entry = InstrumentEntry {
            id: "custom:9".to_owned(),
            profile: InstrumentProfile::from_strings(
                "Studio \"Drop C\"".to_owned(),
                vec![62, 57, 53, 48, 43, 36],
                24,
            ),
            is_builtin: false,
        };
        let snapshot = ActiveInstrumentSnapshot::from_entry(&entry);
        let json = snapshot.to_json();
        assert_eq!(
            ActiveInstrumentSnapshot::from_json(&json),
            Some(snapshot.clone())
        );
        assert_eq!(snapshot.to_profile().strings, entry.profile.strings);
        assert!(ActiveInstrumentSnapshot::from_json("{}").is_none());
    }

    #[test]
    fn parser_decodes_unicode_surrogate_pair() {
        let library = InstrumentLibrary::from_json_lossy(
            r#"{"version":1,"custom":[{"id":"custom:1","name":"\uD834\uDD1E","strings":[40],"max_fret":24}]}"#,
        );
        assert_eq!(library.custom_entries()[0].profile.name, "\u{1D11E}");
    }

    #[test]
    fn builtin_static_metadata_matches_entries() {
        let entries = InstrumentLibrary::builtin_entries();
        assert_eq!(entries.len(), BUILTIN_IDS.len());
        for (entry, (id, name)) in entries.iter().zip(BUILTIN_IDS.iter().zip(BUILTIN_NAMES)) {
            assert_eq!(entry.id, *id);
            assert_eq!(entry.profile.name, *name);
        }
    }

    #[test]
    fn from_json_lossy_handles_200_custom_entries_fast() {
        let mut json = String::from("{\"version\":1,\"custom\":[");
        for i in 1..=200 {
            if i != 1 {
                json.push(',');
            }
            json.push_str(&format!(
                "{{\"id\":\"custom:{i}\",\"name\":\"Instrument {i}\",\"strings\":[64,59,55,50,45,40],\"max_fret\":24}}"
            ));
        }
        json.push_str("]}");
        let started = std::time::Instant::now();
        let library = InstrumentLibrary::from_json_lossy(&json);
        // Generous bound: shared CI runners vary; this only catches pathological load.
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "loading 200 entries took {:?}",
            started.elapsed()
        );
        assert_eq!(library.custom_entries().len(), 200);
        let unique_ids: std::collections::BTreeSet<_> = library
            .custom_entries()
            .iter()
            .map(|entry| entry.id.as_str())
            .collect();
        let unique_names: std::collections::BTreeSet<_> = library
            .custom_entries()
            .iter()
            .map(|entry| entry.profile.name.as_str())
            .collect();
        assert_eq!(unique_ids.len(), 200);
        assert_eq!(unique_names.len(), 200);
    }
}
