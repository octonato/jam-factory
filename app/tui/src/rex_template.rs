// Copyright 2026 Renato Cavalcanti
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Validates shared terminal layouts before expanding them into Rex API layouts.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Value, json};

/// A fully validated shared Rex layout, its floating layers and initial focus.
#[derive(Debug)]
pub struct Template {
    layout: Node,
    floating: Vec<Floating>,
    focus: String,
}

/// A validated floating layer in a Rex template.
#[derive(Debug)]
pub struct Floating {
    bounds: [f64; 4],
    layout: Node,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TemplateConfig {
    layout: Node,
    #[serde(default)]
    floating: Vec<FloatingConfig>,
    focus: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FloatingConfig {
    #[serde(deserialize_with = "bounds")]
    bounds: [f64; 4],
    layout: Node,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Node {
    Block(Block),
    Split(Split),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Block {
    id: String,
    #[serde(default, deserialize_with = "command")]
    command: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Split {
    direction: Direction,
    #[serde(default = "default_ratio", deserialize_with = "ratio")]
    ratio: f64,
    before: Box<Node>,
    after: Box<Node>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Direction {
    Horizontal,
    Vertical,
}

/// Adds a field name to errors from values whose type errors otherwise omit it.
fn field<'de, T: DeserializeOwned, D: Deserializer<'de>>(
    deserializer: D,
    name: &str,
) -> Result<T, D::Error> {
    T::deserialize(deserializer)
        .map_err(|error| serde::de::Error::custom(format!("{name}: {error}")))
}

fn command<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<String>>, D::Error> {
    field(deserializer, "command").map(Some)
}

fn ratio<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    field(deserializer, "ratio")
}

fn bounds<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[f64; 4], D::Error> {
    field(deserializer, "bounds")
}

fn default_ratio() -> f64 {
    0.5
}

impl Template {
    /// Reads and validates the whole template, including every floating layout.
    pub fn read(path: &Path) -> Result<Self, String> {
        let error = |reason| format!("Cannot read Rex template from {}: {reason}", path.display());
        let text = fs::read_to_string(path).map_err(|e| error(e.to_string()))?;
        let config: TemplateConfig =
            serde_json::from_str(&text).map_err(|e| error(e.to_string()))?;

        let mut ids = HashSet::new();
        config.layout.validate(&mut ids).map_err(&error)?;
        for floating in &config.floating {
            let [x, y, width, height] = floating.bounds;
            if !floating.bounds.iter().all(|value| value.is_finite())
                || x < 0.0
                || y < 0.0
                || width <= 0.0
                || height <= 0.0
                || x + width > 1.0
                || y + height > 1.0
            {
                return Err(error(format!(
                    "floating bounds {:?} must fit inside the window with positive width and height",
                    floating.bounds
                )));
            }
            floating.layout.validate(&mut ids).map_err(&error)?;
        }
        if !ids.contains(config.focus.as_str()) {
            return Err(error(format!(
                "focus {:?} does not name a block id",
                config.focus
            )));
        }

        Ok(Self {
            layout: config.layout,
            floating: config
                .floating
                .into_iter()
                .map(|floating| Floating {
                    bounds: floating.bounds,
                    layout: floating.layout,
                })
                .collect(),
            focus: config.focus,
        })
    }

    /// Returns the base layout with every terminal starting in `worktree`.
    pub fn layout(&self, worktree: &str) -> Value {
        self.layout.layout(worktree)
    }

    /// Returns base block ids in Rex's before/after traversal order.
    pub fn pane_ids(&self) -> Vec<&str> {
        self.layout.pane_ids()
    }

    pub fn floating(&self) -> &[Floating] {
        &self.floating
    }

    pub fn focus(&self) -> &str {
        &self.focus
    }
}

impl Floating {
    /// Returns this layer's layout with every terminal starting in `worktree`.
    pub fn layout(&self, worktree: &str) -> Value {
        self.layout.layout(worktree)
    }

    /// Returns this layer's block ids in Rex's before/after traversal order.
    pub fn pane_ids(&self) -> Vec<&str> {
        self.layout.pane_ids()
    }

    pub fn bounds(&self) -> [f64; 4] {
        self.bounds
    }
}

impl Node {
    fn validate<'a>(&'a self, ids: &mut HashSet<&'a str>) -> Result<(), String> {
        match self {
            Self::Block(block) => {
                if block.id.trim().is_empty() || block.id.chars().count() > 128 {
                    return Err(format!(
                        "block id {:?} must be nonblank and at most 128 characters",
                        block.id
                    ));
                }
                if !ids.insert(&block.id) {
                    return Err(format!("duplicate block id {:?}", block.id));
                }
                if let Some(command) = &block.command
                    && command
                        .first()
                        .is_none_or(|executable| executable.is_empty())
                {
                    return Err(format!(
                        "command of block {:?} must contain a nonempty executable",
                        block.id
                    ));
                }
                Ok(())
            }
            Self::Split(split) => {
                if !split.ratio.is_finite() || split.ratio <= 0.0 || split.ratio >= 1.0 {
                    return Err(format!(
                        "split ratio {} must be finite and strictly between 0 and 1",
                        split.ratio
                    ));
                }
                split.before.validate(ids)?;
                split.after.validate(ids)
            }
        }
    }

    fn layout(&self, worktree: &str) -> Value {
        match self {
            Self::Block(block) => {
                let mut options = json!({"cwd": worktree});
                if let Some(command) = &block.command {
                    options["command"] = json!(command);
                }
                json!({"block": {
                    "flavor": "com.superlogical.terminal.shell",
                    "label": block.id,
                    "options": options
                }})
            }
            Self::Split(split) => json!({"split": {
                "direction": match split.direction {
                    Direction::Horizontal => "horizontal",
                    Direction::Vertical => "vertical",
                },
                "ratio": split.ratio,
                "before": split.before.layout(worktree),
                "after": split.after.layout(worktree),
            }}),
        }
    }

    fn pane_ids(&self) -> Vec<&str> {
        match self {
            Self::Block(block) => vec![&block.id],
            Self::Split(split) => {
                let mut ids = split.before.pane_ids();
                ids.extend(split.after.pane_ids());
                ids
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(value: Value) -> Template {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shared template.json");
        std::fs::write(&path, value.to_string()).unwrap();
        Template::read(&path).unwrap()
    }

    fn block(id: &str) -> Value {
        json!({"block": {"id": id}})
    }

    fn split(before: Value, after: Value) -> Value {
        json!({"split": {"direction": "horizontal", "before": before, "after": after}})
    }

    #[test]
    fn expands_nested_layout_and_floats_with_exact_commands_and_cwd() {
        let template = read(json!({
            "layout": {"split": {
                "direction": "horizontal",
                "ratio": 0.6,
                "before": {"block": {"id": "agent", "command": ["/bin/agent tool", "argument with spaces", "", "$HOME"]}},
                "after": {"split": {
                    "direction": "vertical",
                    "before": block("shell"),
                    "after": {"block": {"id": "tests", "command": ["cargo", "test"]}}
                }}
            }},
            "floating": [{
                "bounds": [0.1, 0.2, 0.8, 0.6],
                "layout": split(block("logs"), block("notes"))
            }, {
                "bounds": [0.0, 0.0, 1.0, 1.0],
                "layout": {"block": {"id": "monitor", "command": ["monitor", ""]}}
            }],
            "focus": "notes"
        }));

        assert_eq!(template.pane_ids(), vec!["agent", "shell", "tests"]);
        assert_eq!(template.focus(), "notes");
        assert_eq!(template.floating().len(), 2);
        assert_eq!(template.floating()[0].pane_ids(), vec!["logs", "notes"]);
        assert_eq!(template.floating()[0].bounds(), [0.1, 0.2, 0.8, 0.6]);
        assert_eq!(template.floating()[1].pane_ids(), vec!["monitor"]);
        let cwd = "/worktrees/feature with spaces";
        assert_eq!(
            template.layout(cwd),
            json!({"split": {
                "direction": "horizontal", "ratio": 0.6,
                "before": {"block": {
                    "flavor": "com.superlogical.terminal.shell", "label": "agent",
                    "options": {"cwd": cwd, "command": ["/bin/agent tool", "argument with spaces", "", "$HOME"]}
                }},
                "after": {"split": {
                    "direction": "vertical", "ratio": 0.5,
                    "before": {"block": {
                        "flavor": "com.superlogical.terminal.shell", "label": "shell", "options": {"cwd": cwd}
                    }},
                    "after": {"block": {
                        "flavor": "com.superlogical.terminal.shell", "label": "tests",
                        "options": {"cwd": cwd, "command": ["cargo", "test"]}
                    }}
                }}
            }})
        );
        assert_eq!(
            template.floating()[0].layout(cwd),
            json!({"split": {
                "direction": "horizontal", "ratio": 0.5,
                "before": {"block": {
                    "flavor": "com.superlogical.terminal.shell", "label": "logs", "options": {"cwd": cwd}
                }},
                "after": {"block": {
                    "flavor": "com.superlogical.terminal.shell", "label": "notes", "options": {"cwd": cwd}
                }}
            }})
        );
        assert_eq!(
            template.floating()[1].layout(cwd),
            json!({"block": {
                "flavor": "com.superlogical.terminal.shell", "label": "monitor",
                "options": {"cwd": cwd, "command": ["monitor", ""]}
            }})
        );
    }

    #[test]
    fn defaults_to_a_shell_and_no_floats_and_preserves_valid_id_characters() {
        let id = "é".repeat(128);
        let template = read(json!({"layout": block(&id), "focus": id}));

        assert!(template.floating().is_empty());
        assert_eq!(template.pane_ids(), vec![id.as_str()]);
        assert_eq!(template.focus(), id);
        assert_eq!(
            template.layout("/another/root"),
            json!({"block": {
                "flavor": "com.superlogical.terminal.shell", "label": id,
                "options": {"cwd": "/another/root"}
            }})
        );
    }

    fn assert_invalid(value: Value, expected: &str) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("invalid template.json");
        std::fs::write(&path, value.to_string()).unwrap();

        let error = Template::read(&path).unwrap_err();

        assert!(
            error.contains(&path.display().to_string()),
            "{value}: {error}"
        );
        assert!(error.contains(expected), "{value}: {error}");
    }

    #[test]
    fn rejects_missing_or_unknown_focus_and_missing_layout() {
        for (value, expected) in [
            (json!({"layout": block("shell")}), "focus"),
            (
                json!({"layout": block("shell"), "focus": "missing"}),
                "focus",
            ),
            (json!({"layout": block("shell"), "focus": ""}), "focus"),
            (json!({"layout": block("shell"), "focus": 3}), "string"),
            (json!({"focus": "shell"}), "layout"),
        ] {
            assert_invalid(value, expected);
        }
    }

    #[test]
    fn rejects_unknown_fields_at_every_level_including_nested_nodes() {
        let mut template = json!({"layout": block("shell"), "focus": "shell", "typo": true});
        assert_invalid(template.clone(), "typo");
        template.as_object_mut().unwrap().remove("typo");
        template["layout"]["block"]["cwd"] = json!("/ignored");
        assert_invalid(template, "cwd");

        let mut node = split(block("a"), block("b"));
        node["split"]["ratios"] = json!(0.5);
        assert_invalid(json!({"layout": node, "focus": "a"}), "ratios");
        let mut nested = split(block("a"), block("b"));
        nested["split"]["after"]["block"]["commands"] = json!(["test"]);
        assert_invalid(json!({"layout": nested, "focus": "a"}), "commands");
        assert_invalid(
            json!({
                "layout": block("a"), "focus": "a",
                "floating": [{"bounds": [0, 0, 1, 1], "layout": block("b"), "opacity": 1}]
            }),
            "opacity",
        );
        assert_invalid(
            json!({
                "layout": block("a"), "focus": "a",
                "floating": [{"bounds": [0, 0, 1, 1], "layout": {"split": {
                    "direction": "vertical", "before": block("b"), "after": block("c"), "unknown": true
                }}}]
            }),
            "unknown",
        );
    }

    #[test]
    fn rejects_nodes_with_both_or_neither_block_and_split() {
        for node in [
            json!({}),
            json!({"block": {"id": "a"}, "split": {"direction": "horizontal", "before": block("b"), "after": block("c")}}),
            json!({"block": {"id": "a"}, "typo": true}),
            json!({"blocks": {"id": "a"}}),
            json!({"block": null}),
            json!([]),
        ] {
            assert_invalid(json!({"layout": node, "focus": "a"}), "");
        }
    }

    #[test]
    fn rejects_blank_long_missing_and_duplicate_ids_across_all_layouts() {
        for id in ["".to_string(), " \t\n".to_string(), "é".repeat(129)] {
            assert_invalid(json!({"layout": block(&id), "focus": id}), "id");
        }
        assert_invalid(json!({"layout": {"block": {}}, "focus": "a"}), "id");
        assert_invalid(
            json!({"layout": {"block": {"id": 3}}, "focus": "a"}),
            "string",
        );
        assert_invalid(
            json!({"layout": split(block("a"), block("a")), "focus": "a"}),
            "duplicate",
        );
        assert_invalid(
            json!({
                "layout": block("a"), "focus": "a",
                "floating": [{"bounds": [0, 0, 1, 1], "layout": block("a")}]
            }),
            "duplicate",
        );
        assert_invalid(
            json!({
                "layout": block("a"), "focus": "a",
                "floating": [
                    {"bounds": [0, 0, 1, 1], "layout": block("b")},
                    {"bounds": [0, 0, 1, 1], "layout": split(block("c"), block("b"))}
                ]
            }),
            "duplicate",
        );
    }

    #[test]
    fn rejects_bad_commands() {
        for command in [
            json!([]),
            json!([""]),
            json!(["", "arg"]),
            json!(["test", 3]),
            json!("test"),
            Value::Null,
        ] {
            assert_invalid(
                json!({"layout": {"block": {"id": "a", "command": command}}, "focus": "a"}),
                "command",
            );
        }
    }

    #[test]
    fn rejects_bad_splits() {
        for ratio in [
            json!(0),
            json!(1),
            json!(-0.1),
            json!(1.1),
            json!("0.5"),
            Value::Null,
        ] {
            let mut node = split(block("a"), block("b"));
            node["split"]["ratio"] = ratio;
            assert_invalid(json!({"layout": node, "focus": "a"}), "ratio");
        }
        for direction in [json!("diagonal"), json!(3), Value::Null] {
            let mut node = split(block("a"), block("b"));
            node["split"]["direction"] = direction;
            assert_invalid(json!({"layout": node, "focus": "a"}), "");
        }
        for field in ["before", "after", "direction"] {
            let mut node = split(block("a"), block("b"));
            node["split"].as_object_mut().unwrap().remove(field);
            assert_invalid(json!({"layout": node, "focus": "a"}), field);
        }
    }

    #[test]
    fn rejects_bad_floating_bounds_and_missing_fields() {
        for bounds in [
            json!([-0.1, 0, 0.5, 0.5]),
            json!([0, -0.1, 0.5, 0.5]),
            json!([0, 0, 0, 0.5]),
            json!([0, 0, 0.5, 0]),
            json!([0, 0, -0.5, 0.5]),
            json!([0, 0, 0.5, -0.5]),
            json!([0.6, 0, 0.5, 0.5]),
            json!([0, 0.6, 0.5, 0.5]),
            json!([0, 0, 1]),
            json!([0, 0, 1, 1, 1]),
            json!([0, 0, "1", 1]),
            Value::Null,
        ] {
            assert_invalid(
                json!({"layout": block("a"), "focus": "a", "floating": [{"bounds": bounds, "layout": block("b")}]}),
                "bounds",
            );
        }
        for (floating, expected) in [
            (json!([{"layout": block("b")}]), "bounds"),
            (json!([{"bounds": [0, 0, 1, 1]}]), "layout"),
            (Value::Null, "sequence"),
        ] {
            assert_invalid(
                json!({"layout": block("a"), "focus": "a", "floating": floating}),
                expected,
            );
        }
    }

    #[test]
    fn unreadable_and_malformed_files_name_their_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shared template.json");
        assert!(
            Template::read(&path)
                .unwrap_err()
                .contains(&path.display().to_string())
        );
        assert!(
            Template::read(dir.path())
                .unwrap_err()
                .contains(&dir.path().display().to_string())
        );

        for text in [
            "not json",
            r#"{"layout":{"split":{"direction":"horizontal","ratio":1e999,"before":{"block":{"id":"a"}},"after":{"block":{"id":"b"}}}},"focus":"a"}"#,
            r#"{"layout":{"block":{"id":"a"}},"focus":"a","floating":[{"bounds":[0,0,1e999,1],"layout":{"block":{"id":"b"}}}]}"#,
        ] {
            std::fs::write(&path, text).unwrap();
            assert!(
                Template::read(&path)
                    .unwrap_err()
                    .contains(&path.display().to_string()),
                "{text}"
            );
        }
    }
}
