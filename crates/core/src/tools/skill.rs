use crate::error::Result;
use crate::tools::{Tool, ToolCtx};
use crate::types::Risk;
use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

pub struct Skill;

impl Tool for Skill {
    fn name(&self) -> &'static str { "read_skill" }
    fn description(&self) -> &'static str { "Read a SKILL.md file from ~/.rixagent/skills/<name>/SKILL.md" }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "name": { "type": "string", "description": "The name of the skill folder" } },
            "required": ["name"]
        })
    }
    fn risk(&self, _args: &Value) -> Risk { Risk::Low }
    fn run<'a>(&'a self, args: &'a Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            let name = args["name"].as_str().unwrap_or("");
            let home = std::env::var("HOME").unwrap_or_default();
            let path = PathBuf::from(home).join(".rixagent").join("skills").join(name).join("SKILL.md");
            if path.exists() {
                Ok(fs::read_to_string(&path).unwrap_or_default())
            } else {
                Ok(format!("Skill '{}' not found.", name))
            }
        })
    }
}
