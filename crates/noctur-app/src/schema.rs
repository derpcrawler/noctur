//! The check of a YAML file against mihomo's schema from 1.5, made when the file is saved and before the
//! core checks it. Each problem comes with its line.
//!
//! The schema (draft-07, from MetaCubeX's meta-json-schema) uses about twenty keywords and no formats,
//! so they are checked here rather than by a general JSON Schema crate. Its `errorMessage` texts, which
//! are translated in its three versions, replace the general wording as 1.5's editor does.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use saphyr_parser::{Event, ScanError};
use serde_json::Value;

use crate::editor::Problem;
use crate::lang::{Language, Texts, fill};

/// Problems shown at most: past these the file has a deeper fault.
const SHOWN: usize = 100;
/// Problems looked for at most, before the first of them by line are shown. Each takes memory, and a list can
/// have one for every item.
const FOUND: usize = 10_000;

fn schema(language: Language) -> &'static Value {
    static SCHEMAS: [OnceLock<Value>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let (at, text) = match language {
        Language::English => (0, include_str!("../assets/schemas/meta-json-scheme-en.json")),
        Language::Russian => (1, include_str!("../assets/schemas/meta-json-scheme-ru.json")),
        Language::Chinese => (2, include_str!("../assets/schemas/meta-json-scheme-cn.json")),
    };
    SCHEMAS[at].get_or_init(|| serde_json::from_str(text).unwrap_or(Value::Bool(true)))
}

/// Where a text stops being YAML, and why.
pub fn broken(text: &str) -> Option<Problem> {
    let e = noctur_core::yaml::events(text).find_map(Result::err)?;
    Some(Problem { line: e.marker().line(), message: e.info().to_owned() })
}

/// The problems of a profile, or of any YAML read as one; empty when it passes.
pub fn check(text: &str, t: &Texts) -> Vec<Problem> {
    let instance = match noctur_core::yaml::parse(text) {
        Ok(node) => node.to_json(),
        Err(e) => return vec![broken(text).unwrap_or(Problem { line: 1, message: e.to_string() })],
    };
    let checker = Checker {
        root: schema(t.language),
        t,
        patterns: RefCell::new(HashMap::new()),
        fitting: Cell::new(0),
    };
    let mut found = Vec::new();
    checker.validate(checker.root, &instance, &mut Vec::new(), &mut found);
    checker.prefixed_keys(&instance, &mut found);
    let lines = lines(text, &found);
    let mut problems: Vec<Problem> =
        found.into_iter().zip(lines).map(|(found, line)| Problem { line, message: found.message }).collect();
    problems.sort_by_key(|problem| problem.line);
    problems.dedup();
    problems.truncate(SHOWN);
    problems
}

/// One step from a value to one inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Step<'a> {
    Key(&'a str),
    Item(usize),
}

/// The places problems were found at, and every place on the way to them, as a tree. The first is the top.
#[derive(Default)]
struct Places<'a> {
    inside: HashMap<(usize, Step<'a>), usize>,
    lines: Vec<Option<usize>>,
}

/// The list or mapping being read, with its number in `Places` when problems are in it. `value` is the number
/// of the value that comes next, once its key was read.
enum Frame {
    Map { place: Option<usize>, value: Option<Option<usize>> },
    Seq { place: Option<usize>, next: usize },
}

/// The line of each problem: that of the nearest part of its path that has one, or the first.
fn lines(text: &str, found: &[Found]) -> Vec<usize> {
    if found.is_empty() {
        return Vec::new();
    }
    let mut places = Places { lines: vec![None], ..Default::default() };
    for found in found {
        let mut place = 0;
        for step in &found.path {
            let new = places.lines.len();
            place = *places.inside.entry((place, *step)).or_insert(new);
            if place == new {
                places.lines.push(None);
            }
        }
    }
    // The text was read before, so an error cannot come.
    let _ = places.read(text);
    let line = |found: &Found| {
        let mut place = 0;
        let mut line = places.lines[0];
        for step in &found.path {
            place = places.inside[&(place, *step)];
            line = places.lines[place].or(line);
        }
        line.unwrap_or(1)
    };
    found.iter().map(line).collect()
}

impl Places<'_> {
    fn read(&mut self, text: &str) -> Result<(), ScanError> {
        let mut stack: Vec<Frame> = Vec::new();
        for event in noctur_core::yaml::events(text) {
            let (event, span) = event?;
            let line = span.start.line();
            if matches!(event, Event::SequenceEnd | Event::MappingEnd) {
                stack.pop();
                continue;
            }
            if !matches!(
                event,
                Event::Scalar(..) | Event::Alias(_) | Event::SequenceStart(..) | Event::MappingStart(..)
            ) {
                continue;
            }
            let place = match stack.last_mut() {
                None => Some(0),
                Some(Frame::Seq { place, next }) => {
                    let item = Step::Item(*next);
                    *next += 1;
                    place.and_then(|place| self.inside.get(&(place, item)).copied())
                }
                Some(Frame::Map { place, value: value @ None }) => {
                    let key = match &event {
                        Event::Scalar(key, ..) => {
                            place.and_then(|place| self.inside.get(&(place, Step::Key(key))).copied())
                        }
                        _ => None,
                    };
                    *value = Some(key);
                    key
                }
                Some(Frame::Map { value, .. }) => value.take().flatten(),
            };
            // A value keeps the line of its key.
            if let Some(place) = place {
                self.lines[place].get_or_insert(line);
            }
            match event {
                Event::SequenceStart(..) => stack.push(Frame::Seq { place, next: 0 }),
                Event::MappingStart(..) => stack.push(Frame::Map { place, value: None }),
                _ => {}
            }
        }
        Ok(())
    }
}

struct Found<'i> {
    path: Vec<Step<'i>>,
    message: String,
}

struct Checker<'a> {
    root: &'a Value,
    t: &'a Texts,
    /// Patterns once compiled; None for one the regex crate cannot read, which is then skipped.
    patterns: RefCell<HashMap<String, Option<Regex>>>,
    /// Values that matched a fixed value or a list of them, such as `type: ss`: they tell which shape of
    /// several a value was meant to have.
    fitting: Cell<usize>,
}

fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn has_type(value: &Value, wanted: &str) -> bool {
    match wanted {
        "integer" => value.as_f64().is_some_and(|n| n.fract() == 0.0),
        "number" => value.is_number(),
        wanted => type_of(value) == wanted,
    }
}

impl Checker<'_> {
    fn add<'i>(&self, out: &mut Vec<Found<'i>>, path: &[Step<'i>], message: String) {
        out.push(Found { path: path.to_vec(), message });
    }

    /// The part of the schema a `$ref` such as `#/definitions/rules` names.
    fn resolve(&self, reference: &str) -> Option<&Value> {
        let pointer = reference.strip_prefix('#')?;
        self.root.pointer(pointer)
    }

    fn matches(&self, pattern: &str, text: &str) -> bool {
        let mut patterns = self.patterns.borrow_mut();
        let compiled = patterns.entry(pattern.to_owned()).or_insert_with(|| Regex::new(pattern).ok());
        compiled.as_ref().is_none_or(|regex| regex.is_match(text))
    }

    fn passes<'i>(&self, schema: &Value, instance: &'i Value, path: &mut Vec<Step<'i>>) -> bool {
        self.fits(schema, instance, path).0.is_empty()
    }

    /// The problems, and how many fixed values matched.
    fn fits<'i>(
        &self,
        schema: &Value,
        instance: &'i Value,
        path: &mut Vec<Step<'i>>,
    ) -> (Vec<Found<'i>>, usize) {
        let before = self.fitting.get();
        let mut out = Vec::new();
        self.validate(schema, instance, path, &mut out);
        (out, self.fitting.get() - before)
    }

    fn validate<'i>(
        &self,
        schema: &Value,
        instance: &'i Value,
        path: &mut Vec<Step<'i>>,
        out: &mut Vec<Found<'i>>,
    ) {
        if out.len() >= FOUND {
            return;
        }
        let t = self.t;
        let schema = match schema {
            Value::Bool(true) => return,
            Value::Bool(false) => return self.add(out, path, t.schema_not.into()),
            Value::Object(schema) => schema,
            _ => return,
        };
        let own = schema.get("errorMessage").and_then(Value::as_str);
        let message = |general: String| own.map_or(general, str::to_owned);
        if let Some(target) =
            schema.get("$ref").and_then(Value::as_str).and_then(|reference| self.resolve(reference))
        {
            self.validate(target, instance, path, out);
        }
        if let Some(wanted) = schema.get("type") {
            let names: Vec<&str> = match wanted {
                Value::String(name) => vec![name.as_str()],
                Value::Array(names) => names.iter().filter_map(Value::as_str).collect(),
                _ => Vec::new(),
            };
            if !names.is_empty() && !names.iter().any(|name| has_type(instance, name)) {
                self.add(out, path, message(fill(t.schema_type, &[&names.join(", ")])));
                // Nothing else of this schema applies to a value of another type.
                return;
            }
        }
        if let Some(Value::Array(allowed)) = schema.get("enum") {
            if allowed.contains(instance) {
                self.fitting.set(self.fitting.get() + 1);
            } else {
                let shown: Vec<String> = allowed.iter().map(Value::to_string).collect();
                self.add(out, path, message(fill(t.schema_enum, &[&shown.join(", ")])));
            }
        }
        if let Some(wanted) = schema.get("const") {
            if wanted == instance {
                self.fitting.set(self.fitting.get() + 1);
            } else {
                self.add(out, path, message(fill(t.schema_const, &[&wanted.to_string()])));
            }
        }
        if let (Some(pattern), Some(text)) =
            (schema.get("pattern").and_then(Value::as_str), instance.as_str())
            && !self.matches(pattern, text)
        {
            self.add(out, path, message(fill(t.schema_pattern, &[pattern])));
        }
        if let Some(number) = instance.as_f64() {
            if let Some(least) = schema.get("minimum").and_then(Value::as_f64)
                && number < least
            {
                self.add(out, path, fill(t.schema_minimum, &[&least.to_string()]));
            }
            if let Some(most) = schema.get("maximum").and_then(Value::as_f64)
                && number > most
            {
                self.add(out, path, fill(t.schema_maximum, &[&most.to_string()]));
            }
        }
        if let Value::Object(object) = instance {
            self.object(schema, instance, object, path, out);
        }
        if let (Some(items), Value::Array(values)) = (schema.get("items"), instance) {
            for (at, value) in values.iter().enumerate() {
                let item = match items {
                    Value::Array(each) => each.get(at).unwrap_or(&Value::Bool(true)),
                    one => one,
                };
                path.push(Step::Item(at));
                self.validate(item, value, path, out);
                path.pop();
            }
        }
        if let Some(Value::Array(all)) = schema.get("allOf") {
            for part in all {
                self.validate(part, instance, path, out);
            }
        }
        if let Some(Value::Array(any)) = schema.get("anyOf") {
            // None fits: the problems of the nearest one, as 1.5's editor shows them. The nearest has the
            // most fixed values right (`type: ss` picks the shape of an ss server), then the fewest problems.
            let mut best: Option<(Vec<Found>, usize)> = None;
            for part in any {
                let (found, fitting) = self.fits(part, instance, path);
                if found.is_empty() {
                    best = None;
                    break;
                }
                let nearer = best.as_ref().is_none_or(|(best, best_fitting)| {
                    fitting > *best_fitting || (fitting == *best_fitting && found.len() < best.len())
                });
                if nearer {
                    best = Some((found, fitting));
                }
            }
            out.extend(best.map(|(found, _)| found).unwrap_or_default());
        }
        if let Some(not) = schema.get("not")
            && self.passes(not, instance, path)
        {
            self.add(out, path, t.schema_not.into());
        }
        if let Some(condition) = schema.get("if") {
            let branch = if self.passes(condition, instance, path) { "then" } else { "else" };
            if let Some(branch) = schema.get(branch) {
                self.validate(branch, instance, path, out);
            }
        }
    }

    /// `instance` is the mapping `object` as a value.
    fn object<'i>(
        &self,
        schema: &serde_json::Map<String, Value>,
        instance: &'i Value,
        object: &'i serde_json::Map<String, Value>,
        path: &mut Vec<Step<'i>>,
        out: &mut Vec<Found<'i>>,
    ) {
        let t = self.t;
        if let Some(Value::Array(required)) = schema.get("required") {
            for name in required.iter().filter_map(Value::as_str) {
                if !object.contains_key(name) {
                    self.add(out, path, fill(t.schema_required, &[name]));
                }
            }
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        let patterns = schema.get("patternProperties").and_then(Value::as_object);
        for (name, value) in object {
            path.push(Step::Key(name));
            let mut known = false;
            if let Some(property) = properties.and_then(|properties| properties.get(name)) {
                known = true;
                self.validate(property, value, path, out);
            }
            for (pattern, property) in patterns.into_iter().flatten() {
                if self.matches(pattern, name) {
                    known = true;
                    self.validate(property, value, path, out);
                }
            }
            if !known {
                match schema.get("additionalProperties") {
                    Some(Value::Bool(false)) => {
                        path.pop();
                        self.add(out, path, fill(t.schema_extra, &[name]));
                        path.push(Step::Key(name));
                    }
                    Some(extra @ Value::Object(_)) => self.validate(extra, value, path, out),
                    _ => {}
                }
            }
            path.pop();
        }
        // `dependencies` with a list, and draft 2019's `dependentRequired`: names another one needs.
        for keyword in ["dependencies", "dependentRequired"] {
            for (name, needed) in schema.get(keyword).and_then(Value::as_object).into_iter().flatten() {
                if !object.contains_key(name) {
                    continue;
                }
                match needed {
                    Value::Array(needed) => {
                        for other in needed.iter().filter_map(Value::as_str) {
                            if !object.contains_key(other) {
                                self.add(out, path, fill(t.schema_depends, &[other, name]));
                            }
                        }
                    }
                    needed @ Value::Object(_) => self.validate(needed, instance, path, out),
                    _ => {}
                }
            }
        }
    }

    /// The keys 1.5 adds to the schema for overrides: `+rules` or `rules+` add to a list, `key!` replaces a
    /// mapping.
    fn prefixed_keys<'i>(&self, instance: &'i Value, out: &mut Vec<Found<'i>>) {
        let Value::Object(object) = instance else { return };
        for (name, value) in object {
            let wanted = if name.starts_with('+') || name.ends_with('+') {
                "array"
            } else if name.ends_with('!') {
                "object"
            } else {
                continue;
            };
            if type_of(value) != wanted {
                self.add(out, &[Step::Key(name)], fill(self.t.schema_type, &[wanted]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english() -> &'static Texts {
        crate::lang::texts(Some("en-US"), None)
    }

    // Guards against problems on the wrong line, which would send the user to the wrong place: the line
    // of a list item's key, and of a key deep in a mapping.
    #[test]
    fn a_problem_is_shown_on_its_line() {
        let text = "mixed-port: 7890\nproxies:\n  - name: a\n    type: ss\n    server: 1.1.1.1\n    port: 443\n    cipher: nonsense\n    password: x\n";
        let problems = check(text, english());
        assert!(problems.iter().any(|problem| problem.line == 7), "{problems:?}");
    }

    // Guards against a type mistake passing unseen: a port written as words is refused, with 1.5's wording.
    #[test]
    fn a_wrong_type_is_found() {
        let problems = check("mixed-port: many\n", english());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].line, 1);
        assert!(problems[0].message.contains("integer"), "{}", problems[0].message);
    }

    // Guards against refusing a file the core runs: a usual profile passes, its plain numbers read as numbers.
    #[test]
    fn a_usual_profile_passes() {
        let text = "mixed-port: 7890\nmode: rule\nproxies:\n  - {name: a, type: socks5, server: 127.0.0.1, port: 1080}\n\
                    proxy-groups:\n  - {name: Proxy, type: select, proxies: [a, DIRECT]}\nrules:\n  - DOMAIN-SUFFIX,example.com,Proxy\n  - MATCH,DIRECT\n";
        assert_eq!(check(text, english()), []);
    }

    // Guards against a deeply nested file in an editor filling memory: block nesting has no limit in the
    // parser.
    #[test]
    fn a_deep_file_is_refused() {
        assert!(broken(&"- ".repeat(2000)).is_some());
    }

    // Guards against a list with a problem in every item filling the memory before the first ones
    // are shown.
    #[test]
    fn the_search_for_problems_ends() {
        let t = english();
        let checker = Checker {
            root: schema(t.language),
            t,
            patterns: Default::default(),
            fitting: Default::default(),
        };
        let rules = serde_json::json!({ "rules": vec!["x"; 2 * FOUND] });
        let mut found = Vec::new();
        checker.validate(checker.root, &rules, &mut Vec::new(), &mut found);
        assert_eq!(found.len(), FOUND);
    }

    // Guards against a broken file reaching the core: YAML the parser cannot read is shown with its line.
    #[test]
    fn broken_yaml_is_shown_with_its_line() {
        let problems = check("mode: rule\nproxies: [a, b\nrules: []\n", english());
        assert_eq!(problems.len(), 1);
        assert!(problems[0].line >= 2, "{problems:?}");
    }
}
