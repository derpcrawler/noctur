//! YAML for profiles and settings.
//!
//! Noctur reads a subscription, changes a few keys and writes the result for the core, so every value
//! it does not touch has to reach the core as the subscription wrote it. The tree here keeps the source
//! text of each scalar and only interprets it when asked (`as_i64`, `as_bool`). A library that turns
//! scalars into numbers first loses digits of long numeric passwords and leading zeros.
//!
//! One exception: `short-id` under `reality-opts` is hex text, and a value such as `12e4` written without
//! quotes is refused by the core, so it is always written as a string.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use saphyr_parser::{Event, Input, Marker, Parser, ScalarStyle, ScanError, Span, StrInput, Tag};

/// Nesting allowed in a document. Real profiles stay below 10. Each level indents what is written back by two
/// more spaces for every value in it, so deep nesting would turn a small file into a very large one.
const MAX_DEPTH: usize = 32;
/// The bytes of memory a document may take: its values with their text and tags, and the copies that anchors
/// and aliases make. A profile of 6 MB with 100,000 rules and 5,000 servers takes about 20 MB.
const MAX_WEIGHT: usize = 96 * 1024 * 1024;
/// The memory of a value besides its text: the value itself and the smallest block a text is kept in.
const VALUE_WEIGHT: usize = size_of::<Node>() + 16;
/// The entries a list or a mapping has room for as soon as it has one.
const FIRST_ENTRIES: usize = 4;
/// The steps of the scanner allowed for one event. It takes about one for each value and each sign between
/// values. In a list or mapping in brackets that may turn out to be a key, it goes on to the closing bracket
/// and keeps all it has read, over 100 bytes for each step, before it gives the first event.
const MAX_STEPS: usize = 2_000_000;
const TOO_LARGE: &str = "the file holds too many values";
const TOO_DEEP: &str = "the file is nested too deeply";

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
#[error("{0}")]
pub struct YamlError(pub String);

/// One value. `plain` is true for text written without quotes, which YAML may read as a number, a
/// boolean or null; text with `plain` false is always a string.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Scalar {
    pub text: String,
    pub plain: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Node {
    Scalar(Scalar),
    Seq(Vec<Node>),
    Map(Map),
}

/// A mapping that keeps its order. Keys are unique.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Map {
    entries: Vec<(Scalar, Node)>,
}

impl Scalar {
    fn string(text: impl Into<String>) -> Self {
        Scalar { text: text.into(), plain: false }
    }

    fn plain(text: impl Into<String>) -> Self {
        Scalar { text: text.into(), plain: true }
    }

    fn is_null(&self) -> bool {
        self.plain && matches!(self.text.as_str(), "" | "~" | "null" | "Null" | "NULL")
    }

    fn as_bool(&self) -> Option<bool> {
        if !self.plain {
            return None;
        }
        match self.text.as_str() {
            "true" | "True" | "TRUE" => Some(true),
            "false" | "False" | "FALSE" => Some(false),
            _ => None,
        }
    }

    fn as_i64(&self) -> Option<i64> {
        if !self.plain {
            return None;
        }
        let text = self.text.as_str();
        if let Some(hex) = text.strip_prefix("0x") {
            return is_digits(hex, 16).then(|| i64::from_str_radix(hex, 16).ok())?;
        }
        if let Some(octal) = text.strip_prefix("0o") {
            return is_digits(octal, 8).then(|| i64::from_str_radix(octal, 8).ok())?;
        }
        let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
        is_digits(digits, 10).then(|| text.parse().ok())?
    }

    fn as_f64(&self) -> Option<f64> {
        if let Some(int) = self.as_i64() {
            return Some(int as f64);
        }
        if !self.plain {
            return None;
        }
        let digits = self.text.strip_prefix(['-', '+']).unwrap_or(&self.text);
        // Rust also parses "inf", "nan" and "infinity", which YAML reads as strings.
        let number_like = digits.starts_with(|c: char| c.is_ascii_digit() || c == '.')
            && digits.chars().any(|c| c.is_ascii_digit())
            && digits.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '-' | '+'));
        number_like.then(|| self.text.parse().ok())?
    }

    /// The text when YAML reads this scalar as a string.
    fn as_str(&self) -> Option<&str> {
        let other = self.is_null() || self.as_bool().is_some() || self.as_f64().is_some();
        (!self.plain || !other).then_some(&self.text)
    }
}

fn is_digits(text: &str, radix: u32) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_digit(radix))
}

impl From<&str> for Node {
    fn from(text: &str) -> Self {
        Node::Scalar(Scalar::string(text))
    }
}

impl From<String> for Node {
    fn from(text: String) -> Self {
        Node::Scalar(Scalar::string(text))
    }
}

impl From<bool> for Node {
    fn from(value: bool) -> Self {
        Node::Scalar(Scalar::plain(if value { "true" } else { "false" }))
    }
}

impl From<i64> for Node {
    fn from(value: i64) -> Self {
        Node::Scalar(Scalar::plain(value.to_string()))
    }
}

impl From<u16> for Node {
    fn from(value: u16) -> Self {
        Node::from(i64::from(value))
    }
}

impl From<Map> for Node {
    fn from(map: Map) -> Self {
        Node::Map(map)
    }
}

impl<T: Into<Node>> From<Vec<T>> for Node {
    fn from(items: Vec<T>) -> Self {
        Node::Seq(items.into_iter().map(Into::into).collect())
    }
}

impl Node {
    pub fn null() -> Self {
        Node::Scalar(Scalar::plain("null"))
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Node::Scalar(s) if s.is_null())
    }

    pub fn as_bool(&self) -> Option<bool> {
        self.as_scalar()?.as_bool()
    }

    pub fn as_i64(&self) -> Option<i64> {
        self.as_scalar()?.as_i64()
    }

    /// The text of a string value; None for numbers, booleans, null, lists and mappings.
    pub fn as_str(&self) -> Option<&str> {
        self.as_scalar()?.as_str()
    }

    pub fn as_scalar(&self) -> Option<&Scalar> {
        match self {
            Node::Scalar(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_seq(&self) -> Option<&Vec<Node>> {
        match self {
            Node::Seq(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_seq_mut(&mut self) -> Option<&mut Vec<Node>> {
        match self {
            Node::Seq(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&Map> {
        match self {
            Node::Map(map) => Some(map),
            _ => None,
        }
    }

    pub fn as_map_mut(&mut self) -> Option<&mut Map> {
        match self {
            Node::Map(map) => Some(map),
            _ => None,
        }
    }

    /// The truth of a value as JavaScript sees it, which is how 1.5 tests its settings: null, false, 0
    /// and the empty string are false, everything else is true.
    pub fn is_truthy(&self) -> bool {
        match self {
            Node::Scalar(s) => {
                if s.is_null() {
                    false
                } else if let Some(b) = s.as_bool() {
                    b
                } else if let Some(n) = s.as_f64() {
                    n != 0.0
                } else {
                    !s.text.is_empty()
                }
            }
            _ => true,
        }
    }

    /// A list or mapping without entries, or an empty string.
    pub fn is_empty(&self) -> bool {
        match self {
            Node::Scalar(s) => !s.plain && s.text.is_empty(),
            Node::Seq(items) => items.is_empty(),
            Node::Map(map) => map.is_empty(),
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::Value;
        match self {
            Node::Scalar(s) => {
                if s.is_null() {
                    Value::Null
                } else if let Some(b) = s.as_bool() {
                    Value::Bool(b)
                } else if let Some(i) = s.as_i64() {
                    Value::from(i)
                } else if let Some(f) = s.as_f64() {
                    Value::from(f)
                } else {
                    Value::String(s.text.clone())
                }
            }
            Node::Seq(items) => Value::Array(items.iter().map(Node::to_json).collect()),
            Node::Map(map) => {
                Value::Object(map.iter().map(|(key, value)| (key.to_owned(), value.to_json())).collect())
            }
        }
    }

    pub fn from_json(value: &serde_json::Value) -> Node {
        use serde_json::Value;
        match value {
            Value::Null => Node::null(),
            Value::Bool(b) => Node::from(*b),
            Value::Number(n) => Node::Scalar(Scalar::plain(n.to_string())),
            Value::String(s) => Node::from(s.as_str()),
            Value::Array(items) => Node::Seq(items.iter().map(Node::from_json).collect()),
            Value::Object(map) => {
                Node::Map(map.iter().map(|(key, value)| (key.as_str(), Node::from_json(value))).collect())
            }
        }
    }
}

impl<K: Into<String>, V: Into<Node>> FromIterator<(K, V)> for Map {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut map = Map::default();
        for (key, value) in iter {
            map.set(key, value);
        }
        map
    }
}

impl Map {
    pub fn new() -> Self {
        Map::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Node)> {
        self.entries.iter().map(|(key, value)| (key.text.as_str(), value))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&str, &mut Node)> {
        self.entries.iter_mut().map(|(key, value)| (key.text.as_str(), value))
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(key, _)| key.text.as_str())
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn get(&self, key: &str) -> Option<&Node> {
        self.entries.iter().find(|(k, _)| k.text == key).map(|(_, value)| value)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Node> {
        self.entries.iter_mut().find(|(k, _)| k.text == key).map(|(_, value)| value)
    }

    /// Follows `path` through nested mappings.
    pub fn at(&self, path: &[&str]) -> Option<&Node> {
        let (first, rest) = path.split_first()?;
        let node = self.get(first)?;
        if rest.is_empty() { Some(node) } else { node.as_map()?.at(rest) }
    }

    pub fn map(&self, key: &str) -> Option<&Map> {
        self.get(key)?.as_map()
    }

    pub fn map_mut(&mut self, key: &str) -> Option<&mut Map> {
        self.get_mut(key)?.as_map_mut()
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn bool(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }

    pub fn i64(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_i64()
    }

    /// True when the key exists and its value is true in the sense of `Node::is_truthy`.
    pub fn truthy(&self, key: &str) -> bool {
        self.get(key).is_some_and(Node::is_truthy)
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Node>) {
        let key = key.into();
        match self.get_mut(&key) {
            Some(slot) => *slot = value.into(),
            None => self.entries.push((Scalar::string(key), value.into())),
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<Node> {
        let index = self.entries.iter().position(|(k, _)| k.text == key)?;
        Some(self.entries.remove(index).1)
    }

    /// Merges `other` into this mapping: mappings merge key by key, everything else replaces. A key
    /// that ends with `!` replaces the whole mapping, and `<key>` stands for a key that itself ends
    /// with `!`, as in 1.5.
    pub fn merge(&mut self, other: &Map) {
        for (key, value) in other.iter() {
            match value {
                Node::Map(theirs) => {
                    if let Some(whole) = key.strip_suffix('!') {
                        self.set(unwrap_key(whole), value.clone());
                        continue;
                    }
                    let key = unwrap_key(key);
                    if self.map(key).is_none() {
                        self.set(key, Map::new());
                    }
                    if let Some(ours) = self.map_mut(key) {
                        ours.merge(theirs);
                    }
                }
                Node::Seq(_) => self.set(unwrap_key(key), value.clone()),
                Node::Scalar(_) => self.set(key, value.clone()),
            }
        }
    }

    pub fn to_yaml(&self) -> String {
        if self.is_empty() {
            return "{}\n".into();
        }
        let mut out = String::new();
        write_map(self, 0, &mut out);
        out.push('\n');
        out
    }
}

fn unwrap_key(key: &str) -> &str {
    key.strip_prefix('<').and_then(|k| k.strip_suffix('>')).unwrap_or(key)
}

impl From<ScanError> for YamlError {
    fn from(e: ScanError) -> Self {
        YamlError(e.to_string())
    }
}

/// The start of a text from a file, short enough for a message.
fn excerpt(text: &str) -> Cow<'_, str> {
    match text.char_indices().nth(100) {
        Some((end, _)) => format!("{}…", &text[..end]).into(),
        None => text.into(),
    }
}

/// The text of a document as the scanner reads it. It ends early once `steps` passes `MAX_STEPS`: the scanner
/// looks for the end before each step.
struct Text<'a> {
    rest: StrInput<'a>,
    steps: Rc<Cell<usize>>,
}

impl Input for Text<'_> {
    #[inline]
    fn next_is_z(&self) -> bool {
        self.steps.set(self.steps.get() + 1);
        self.steps.get() > MAX_STEPS || self.rest.next_is_z()
    }

    #[inline]
    fn lookahead(&mut self, count: usize) {
        self.rest.lookahead(count);
    }

    #[inline]
    fn buflen(&self) -> usize {
        self.rest.buflen()
    }

    #[inline]
    fn bufmaxlen(&self) -> usize {
        self.rest.bufmaxlen()
    }

    #[inline]
    fn raw_read_ch(&mut self) -> char {
        self.rest.raw_read_ch()
    }

    #[inline]
    fn raw_read_non_breakz_ch(&mut self) -> Option<char> {
        self.rest.raw_read_non_breakz_ch()
    }

    #[inline]
    fn skip(&mut self) {
        self.rest.skip();
    }

    #[inline]
    fn skip_n(&mut self, count: usize) {
        self.rest.skip_n(count);
    }

    #[inline]
    fn peek(&self) -> char {
        self.rest.peek()
    }

    #[inline]
    fn peek_nth(&self, n: usize) -> char {
        self.rest.peek_nth(n)
    }

    #[inline]
    fn peek_opt(&self) -> Option<char> {
        self.rest.peek_opt()
    }
}

/// What the parser finds in a document, one after the other, with its place. Ends with an error where the
/// document is nested too deeply or would take too much memory.
pub struct Events<'a> {
    parser: Parser<'a, Text<'a>>,
    steps: Rc<Cell<usize>>,
    /// Where the last event starts.
    at: Marker,
    depth: usize,
    weight: usize,
}

pub fn events(text: &str) -> Events<'_> {
    let steps = Rc::new(Cell::new(0));
    let rest = StrInput::new(text.strip_prefix('\u{feff}').unwrap_or(text));
    Events {
        parser: Parser::new(Text { rest, steps: steps.clone() }),
        steps,
        at: Marker::default(),
        depth: 0,
        weight: 0,
    }
}

impl<'a> Iterator for Events<'a> {
    type Item = Result<(Event<'a>, Span), ScanError>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.steps.set(0);
        let next = self.parser.next()?;
        let checked = match &next {
            Ok((event, span)) => {
                self.at = span.start;
                self.check(event)
            }
            Err(e) => {
                self.at = *e.marker();
                Ok(())
            }
        };
        let read_on = self.steps.get() <= MAX_STEPS;
        Some(match checked {
            Ok(()) if read_on => next,
            Ok(()) => Err(self.error(TOO_LARGE)),
            Err(e) => Err(e),
        })
    }
}

impl Events<'_> {
    #[inline]
    fn check(&mut self, event: &Event) -> Result<(), ScanError> {
        match event {
            Event::SequenceStart(..) | Event::MappingStart(..) => self.depth += 1,
            Event::SequenceEnd | Event::MappingEnd => self.depth -= 1,
            _ => {}
        }
        if self.depth > MAX_DEPTH {
            return Err(self.error(TOO_DEEP));
        }
        self.add(weight(event))
    }

    /// Counts memory, before it is taken.
    fn add(&mut self, weight: usize) -> Result<(), ScanError> {
        self.weight = self.weight.saturating_add(weight);
        if self.weight > MAX_WEIGHT { Err(self.error(TOO_LARGE)) } else { Ok(()) }
    }

    fn error(&self, text: &str) -> ScanError {
        ScanError::new_str(self.at, text)
    }
}

/// The memory of the value an event starts.
fn weight(event: &Event) -> usize {
    // The parser copies the prefix a `%TAG` line gives to every tag that uses it.
    let tagged = |tag: &Option<Cow<Tag>>| tag.as_ref().map_or(0, |tag| tag.handle.len() + tag.suffix.len());
    match event {
        // A control character is written as six.
        Event::Scalar(text, _, _, tag) => {
            VALUE_WEIGHT + text.len() + 5 * text.bytes().filter(u8::is_ascii_control).count() + tagged(tag)
        }
        Event::SequenceStart(_, tag) => VALUE_WEIGHT + FIRST_ENTRIES * size_of::<Node>() + tagged(tag),
        Event::MappingStart(_, tag) => {
            VALUE_WEIGHT + FIRST_ENTRIES * size_of::<(Scalar, Node)>() + tagged(tag)
        }
        _ => 0,
    }
}

/// Reads a document. An empty one gives an empty mapping.
pub fn parse(text: &str) -> Result<Node, YamlError> {
    let mut reader = Reader { events: events(text), anchors: HashMap::new() };
    let mut document = None;
    loop {
        match reader.next()? {
            Event::StreamStart | Event::DocumentStart(_) | Event::DocumentEnd | Event::Nothing => {}
            Event::StreamEnd => break,
            _ if document.is_some() => {
                return Err(YamlError("the file holds more than one YAML document".into()));
            }
            event => document = Some(reader.node(event, 0)?.0),
        }
    }
    let mut node = document.unwrap_or(Node::Map(Map::new()));
    if node.is_null() {
        node = Node::Map(Map::new());
    }
    quote_short_ids(&mut node, false);
    Ok(node)
}

/// Reads a document whose top level should be a mapping. Any other top level gives an empty mapping.
pub fn parse_map(text: &str) -> Result<Map, YamlError> {
    Ok(match parse(text)? {
        Node::Map(map) => map,
        _ => Map::new(),
    })
}

/// The memory a node takes, and how many levels it has below it.
#[derive(Clone, Copy)]
struct Measure {
    weight: usize,
    levels: usize,
}

impl Measure {
    /// The node holds another one.
    fn add(&mut self, inner: Measure) {
        self.weight += inner.weight;
        self.levels = self.levels.max(inner.levels + 1);
    }
}

struct Reader<'a> {
    events: Events<'a>,
    /// Anchored nodes with the measure of each.
    anchors: HashMap<usize, (Node, Measure)>,
}

impl<'a> Reader<'a> {
    fn next(&mut self) -> Result<Event<'a>, YamlError> {
        match self.events.next() {
            Some(Ok((event, _))) => Ok(event),
            Some(Err(e)) => Err(e.into()),
            None => Ok(Event::StreamEnd),
        }
    }

    /// Builds the node `event` starts; also gives its measure.
    fn node(&mut self, event: Event<'a>, depth: usize) -> Result<(Node, Measure), YamlError> {
        let mut size = Measure { weight: weight(&event), levels: 0 };
        let (anchor, node) = match event {
            Event::Scalar(text, style, anchor, tag) => (anchor, Node::Scalar(scalar(text, style, tag))),
            Event::Alias(id) => {
                let unknown = || YamlError("an alias refers to an unknown anchor".into());
                let size = self.anchors.get(&id).ok_or_else(unknown)?.1;
                // An alias brings its own levels: aliases inside each other would exhaust the stack.
                if depth + size.levels > MAX_DEPTH {
                    return Err(self.events.error(TOO_DEEP).into());
                }
                self.events.add(size.weight)?;
                return Ok((self.anchors[&id].0.clone(), size));
            }
            Event::SequenceStart(anchor, _) => {
                let mut items = Vec::new();
                loop {
                    match self.next()? {
                        Event::SequenceEnd => break,
                        event => {
                            let (item, n) = self.node(event, depth + 1)?;
                            size.add(n);
                            items.push(item);
                        }
                    }
                }
                (anchor, Node::Seq(items))
            }
            Event::MappingStart(anchor, _) => (anchor, Node::Map(self.mapping(depth, &mut size)?)),
            other => return Err(YamlError(format!("unexpected YAML content: {other:?}"))),
        };
        if anchor > 0 {
            // The copy counts as an alias does: anchors inside each other copy the innermost again and again.
            self.events.add(size.weight)?;
            self.anchors.insert(anchor, (node.clone(), size));
        }
        Ok((node, size))
    }

    fn mapping(&mut self, depth: usize, size: &mut Measure) -> Result<Map, YamlError> {
        let mut map = Map::new();
        let mut seen = HashSet::new();
        let mut merged = Vec::new();
        loop {
            let (key, k) = match self.next()? {
                Event::MappingEnd => break,
                event => self.node(event, depth + 1)?,
            };
            let event = self.next()?;
            let (value, n) = self.node(event, depth + 1)?;
            size.add(k);
            size.add(n);
            let Node::Scalar(key) = key else {
                return Err(YamlError("a key is a list or a mapping".into()));
            };
            if key.plain && key.text == "<<" {
                merged.push(value);
                continue;
            }
            if !seen.insert(key.text.clone()) {
                return Err(YamlError(format!("the key \"{}\" appears twice", excerpt(&key.text))));
            }
            map.entries.push((key, value));
        }
        // Merge keys: the mapping's own keys win, then the first source that has the key.
        for source in merged {
            let sources = match source {
                Node::Seq(items) => items,
                single => vec![single],
            };
            for source in sources {
                let Node::Map(source) = source else {
                    return Err(YamlError("a merge key needs a mapping".into()));
                };
                for (key, value) in source.entries {
                    if seen.insert(key.text.clone()) {
                        map.entries.push((key, value));
                    }
                }
            }
        }
        Ok(map)
    }
}

fn scalar(text: Cow<'_, str>, style: ScalarStyle, tag: Option<Cow<'_, Tag>>) -> Scalar {
    let tagged_string = tag.is_some_and(|tag| {
        (tag.handle == "tag:yaml.org,2002:" && tag.suffix == "str")
            || (tag.handle.is_empty() && tag.suffix == "!")
    });
    let plain = style == ScalarStyle::Plain && !tagged_string && !text.contains('\n');
    Scalar { text: text.into_owned(), plain }
}

fn quote_short_ids(node: &mut Node, in_reality: bool) {
    match node {
        Node::Scalar(_) => {}
        Node::Seq(items) => items.iter_mut().for_each(|item| quote_short_ids(item, in_reality)),
        Node::Map(map) => {
            for (key, value) in map.iter_mut() {
                if let (true, "short-id", Node::Scalar(s)) = (in_reality, key, &mut *value)
                    && !s.is_null()
                {
                    s.plain = false;
                }
                quote_short_ids(value, in_reality || key == "reality-opts");
            }
        }
    }
}

// Writing. Every writer starts at the column `indent` and ends without a line break.

fn new_line(indent: usize, out: &mut String) {
    out.push('\n');
    out.extend(std::iter::repeat_n(' ', indent));
}

fn write_map(map: &Map, indent: usize, out: &mut String) {
    for (i, (key, value)) in map.entries.iter().enumerate() {
        if i > 0 {
            new_line(indent, out);
        }
        write_scalar(key, out);
        out.push(':');
        match value {
            Node::Map(inner) if !inner.is_empty() => {
                new_line(indent + 2, out);
                write_map(inner, indent + 2, out);
            }
            Node::Seq(items) if !items.is_empty() => {
                new_line(indent + 2, out);
                write_seq(items, indent + 2, out);
            }
            small => {
                out.push(' ');
                write_small(small, out);
            }
        }
    }
}

fn write_seq(items: &[Node], indent: usize, out: &mut String) {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            new_line(indent, out);
        }
        out.push_str("- ");
        match item {
            Node::Map(inner) if !inner.is_empty() => write_map(inner, indent + 2, out),
            Node::Seq(inner) if !inner.is_empty() => write_seq(inner, indent + 2, out),
            small => write_small(small, out),
        }
    }
}

fn write_small(node: &Node, out: &mut String) {
    match node {
        Node::Scalar(s) => write_scalar(s, out),
        Node::Seq(_) => out.push_str("[]"),
        Node::Map(_) => out.push_str("{}"),
    }
}

fn write_scalar(s: &Scalar, out: &mut String) {
    if s.is_null() {
        out.push_str("null");
    } else if (s.plain && may_be_typed(&s.text)) || safe_without_quotes(&s.text) {
        out.push_str(&s.text);
    } else {
        write_quoted(&s.text, out);
    }
}

/// True for unquoted text that a reader may take as a number, a switch or a date, so that quotes would change
/// it. Everything else a file has without quotes is a string and gets them when it needs them: the core's
/// reader ends a line at characters that are plain text here, and what follows would become keys of their own.
fn may_be_typed(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        && text.contains(|c: char| c.is_ascii_alphanumeric())
        && text.bytes().all(|b| b.is_ascii_graphic())
        && !text.ends_with(':')
}

/// True for text every YAML reader takes as the same string without quotes. Anything that could be
/// read as another type, by YAML 1.1 readers too, or that has a special meaning, is quoted.
fn safe_without_quotes(text: &str) -> bool {
    const WORDS: [&str; 9] = ["true", "false", "null", "yes", "no", "on", "off", "y", "n"];
    text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')
        && !text.ends_with([':', ' '])
        && !text.contains(": ")
        && !text.contains(" #")
        && text.chars().all(|c| !needs_escape(c))
        && !WORDS.contains(&text.to_ascii_lowercase().as_str())
}

fn needs_escape(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}')
}

fn write_quoted(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if needs_escape(c) => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewrite(text: &str) -> String {
        parse_map(text).unwrap().to_yaml()
    }

    // Guards against a password or id reaching the core with other digits than the subscription's.
    #[test]
    fn numbers_keep_their_text() {
        let text = "a: 1234567890123456789012\nb: 0123\nc: 12e4\nd: 1.50\ne: 0x1F\n";
        assert_eq!(rewrite(text), text);
    }

    // Guards against the core refusing a node because its REALITY short id reads as a number.
    #[test]
    fn short_id_is_written_as_a_string() {
        let out = rewrite(
            "x: &r {short-id: 12e4}\nproxies:\n  - reality-opts: {public-key: k, short-id: 0123}\n  - reality-opts: *r\nshort-id: 12\n",
        );
        assert!(out.contains("short-id: \"0123\""), "{out}");
        assert!(out.contains("short-id: \"12e4\""), "{out}");
        assert!(out.ends_with("\nshort-id: 12\n"), "{out}");
    }

    // Guards against a string turning into another type when it is written back, for any reader.
    #[test]
    fn strings_survive_writing() {
        let values = [
            "",
            " ",
            "true",
            "No",
            "y",
            "null",
            "~",
            "12",
            "0x1f",
            "1_000",
            "2001-01-01",
            "-",
            "- a",
            "a: b",
            "a:",
            "a #b",
            "#a",
            "*a",
            "&a",
            "!a",
            "{a}",
            "[a]",
            "%a",
            "@a",
            "`a",
            "|",
            ">",
            "'a'",
            "\"a\"",
            "a\\b",
            "a\nb",
            "a\tb",
            "a\r\n",
            "\u{85}",
            "\u{2028}",
            "\u{feff}a",
            "\u{7}",
            "🇩🇪 Германия, #1",
            "<<",
            "=",
            ".inf",
            "https://a.b/c?d=e&f=g#h",
            "DOMAIN-SUFFIX,a.b,Proxy",
            "trailing ",
            "a, b",
            "a]b",
        ];
        let mut map = Map::new();
        for (i, value) in values.iter().enumerate() {
            map.set(format!("k{i}"), *value);
            map.set(*value, format!("v{i}"));
        }
        map.set("list", values.to_vec());
        let text = map.to_yaml();
        // YAML 1.1 readers take a bare y as true.
        assert!(text.contains("\"y\": "), "{text}");
        let back = parse_map(&text).unwrap();
        for (i, value) in values.iter().enumerate() {
            assert_eq!(back.str(&format!("k{i}")), Some(*value), "{text}");
            assert_eq!(back.str(value), Some(format!("v{i}").as_str()), "{value:?} as a key\n{text}");
            assert_eq!(back.get("list").unwrap().as_seq().unwrap()[i].as_str(), Some(*value));
        }
    }

    // Guards against nested lists and mappings ending up at the wrong level.
    #[test]
    fn structure_survives_writing() {
        let text =
            "a:\n- - 1\n  - {b: [], c: {}}\n- d:\n    e: [x, {f: g}]\n  h: |\n    two\n    lines\nz:\n";
        let tree = parse(text).unwrap();
        let out = tree.as_map().unwrap().to_yaml();
        assert_eq!(parse(&out).unwrap().to_json(), tree.to_json(), "{out}");
    }

    // Guards against a profile that relies on anchors and merge keys losing its shared settings.
    #[test]
    fn merge_keys_fill_in_what_is_missing() {
        let map = parse_map(
            "base: &b {type: vless, port: 1}\nmore: &m {port: 2, udp: true}\nnode:\n  port: 443\n  <<: [*b, *m]\n",
        )
        .unwrap();
        let node = map.map("node").unwrap();
        assert_eq!(node.i64("port"), Some(443));
        assert_eq!(node.str("type"), Some("vless"));
        assert_eq!(node.bool("udp"), Some(true));
        assert!(!node.contains("<<"));
        // A key written twice would make the core refuse the file.
        assert_eq!(parse_map(&map.to_yaml()).unwrap(), map);
    }

    // Guards against a subscription that freezes or crashes the app.
    #[test]
    fn hostile_documents_are_refused() {
        let mut bomb = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        // Ten million values of one letter: few bytes of text, but half a gigabyte of memory.
        for i in 1..7 {
            let refs = vec![format!("*a{}", i - 1); 10].join(", ");
            bomb += &format!("a{i}: &a{i} [{refs}]\n");
        }
        assert!(parse(&bomb).is_err());
        // Few values, but each alias copies a long text.
        let long = format!(
            "s: &s {}
list: [{}]
",
            "x".repeat(1024 * 1024),
            vec!["*s"; 100].join(", ")
        );
        assert!(parse(&long).is_err());
        // Control characters, which are written six times as long as they are.
        let bells = format!("s: &s \"{}\"\nlist: [{}]\n", "\\a".repeat(200_000), vec!["*s"; 100].join(","));
        assert!(parse(&bells).is_err());
        // No alias at all: each of the anchors around a list keeps a copy of it.
        let anchors: String = (0..100).map(|i| format!("&n{i} [")).collect();
        assert!(parse(&format!("a: {anchors}{}{}", "x,".repeat(200_000), "]".repeat(100))).is_err());
        // Each alias lies within the depth allowed, and brings more: 12,000 levels from 36 KB.
        let mut deep = format!("p0: &a0 {}{}\n", "[".repeat(30), "]".repeat(30));
        for i in 1..400 {
            deep += &format!("p{i}: &a{i} {}*a{}{}\n", "[".repeat(30), i - 1, " ]".repeat(30));
        }
        assert!(parse(&deep).is_err());
        assert!(parse(&"[".repeat(100_000)).is_err());
        assert!(parse(&"- ".repeat(100_000)).is_err());
        assert!(parse("a: 1\na: 2\n").is_err());
        assert!(parse("a: *nope\n").is_err());
        assert!(parse("a: [1\n").is_err());
        // A prefix that is copied for every tag.
        let tags = format!("%TAG !! {}\n---\na: [{}]", "t".repeat(1024 * 1024), "!!b c,".repeat(200));
        assert!(parse(&tags).is_err());
        // Each of the values is written on a line of its own, 200 characters from its start.
        assert!(parse(&format!("a: {}{}{}", "[".repeat(100), "b,".repeat(1000), "]".repeat(100))).is_err());
    }

    // Guards against a file that fills the memory without a single alias: small mappings take a hundred times
    // their text.
    #[test]
    fn many_small_values_are_refused() {
        assert!(parse(&format!("a: [{}]", "{b},".repeat(300_000))).is_err());
    }

    // Guards against the parser filling the memory by itself: it keeps all pieces of a document in brackets
    // before it gives the first value.
    #[test]
    fn a_long_document_in_brackets_is_refused() {
        assert!(parse(&format!("{{a: [{}]}}", "b,".repeat(MAX_STEPS / 2))).is_err());
    }

    // Guards against a message of many megabytes, which freezes the window that shows it.
    #[test]
    fn a_refusal_quotes_little_of_the_file() {
        let key = "k".repeat(200_000);
        let refusal = parse(&format!("? {key}\n: 1\n? {key}\n: 2\n")).unwrap_err().to_string();
        assert!(refusal.contains("kkk") && refusal.len() < 500, "{} bytes", refusal.len());
    }

    // Guards against an empty or plain text file (an error page, base64 links) read as settings.
    #[test]
    fn documents_without_a_mapping_give_no_keys() {
        for text in ["", "# only a comment\n", "null", "dmxlc3M6Ly8=", "- a\n"] {
            assert!(parse_map(text).unwrap().is_empty(), "{text:?}");
        }
        assert_eq!(parse_map("\u{feff}a: 1").unwrap().i64("a"), Some(1));
    }

    // Guards against a patch wiping settings next to the one it changes.
    #[test]
    fn merge_replaces_lists_and_keeps_other_keys() {
        let mut map = parse_map("tun: {enable: false, mtu: 1500, dns-hijack: [a, b]}\nmode: rule\n").unwrap();
        map.merge(&parse_map("tun: {enable: true, dns-hijack: [c]}\nnew: {x: 1}\nmode: {a: 1}\n").unwrap());
        assert_eq!(
            serde_json::to_string(&Node::Map(map).to_json()).unwrap(),
            r#"{"mode":{"a":1},"new":{"x":1},"tun":{"dns-hijack":["c"],"enable":true,"mtu":1500}}"#
        );
    }
}
