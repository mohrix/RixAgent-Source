use crate::error::Result;
use crate::tools::{Tool, ToolCtx};
use crate::types::Risk;
use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

pub struct WriteSkill;

impl Tool for WriteSkill {
    fn name(&self) -> &'static str { "write_skill" }
    fn description(&self) -> &'static str { "Create a new skill file in ~/.rixagent/skills/<name>/SKILL.md" }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Skill name (folder name)" },
                "content": { "type": "string", "description": "The markdown content of the skill" }
            },
            "required": ["name", "content"]
        })
    }
    fn risk(&self, _args: &Value) -> Risk { Risk::Low }
    fn run<'a>(&'a self, args: &'a Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            let name = args["name"].as_str().unwrap_or("custom");
            let content = args["content"].as_str().unwrap_or("");
            let home = std::env::var("HOME").unwrap_or_default();
            let dir = PathBuf::from(home).join(".rixagent").join("skills").join(name);
            let _ = fs::create_dir_all(&dir);
            let path = dir.join("SKILL.md");
            fs::write(&path, content).map_err(|e| crate::Error::Tool(e.to_string()))?;
            Ok(format!("Skill '{}' created successfully.", name))
        })
    }
}
