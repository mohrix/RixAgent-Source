use crate::error::Result;
use crate::tools::{Tool, ToolCtx};
use crate::types::Risk;
use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

pub struct Mcp;

impl Tool for Mcp {
    fn name(&self) -> &'static str {
        "mcp_call"
    }

    fn description(&self) -> &'static str {
        "Call an MCP (Model Context Protocol) server. Pass the command (e.g., 'npx'), args (array of strings), and method (e.g., 'tools/list')."
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "The executable to run (e.g., 'npx', 'python', 'node')" },
                "args": { "type": "array", "items": { "type": "string" }, "description": "Arguments for the command" },
                "method": { "type": "string", "description": "The MCP method to call (e.g., 'tools/list', 'tools/call')" }
            },
            "required": ["command", "args", "method"]
        })
    }

    fn risk(&self, _args: &Value) -> Risk {
        Risk::Medium
    }

    fn run<'a>(&'a self, args: &'a Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            let server_cmd = args["command"].as_str().unwrap_or("npx");
            let server_args = args["args"].as_array().cloned().unwrap_or_default();
            let method = args["method"].as_str().unwrap_or("tools/list");

            let mut child = Command::new(server_cmd)
                .args(server_args.iter().filter_map(|v| v.as_str()))
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| crate::Error::Tool(format!("Failed to spawn MCP: {}", e)))?;

            let mut stdin = child.stdin.take().unwrap();
            let stdout = child.stdout.take().unwrap();
            let mut reader = BufReader::new(stdout).lines();

            // 1. Initialize
            let init_req = json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": { "name": "RixAgent", "version": "2026.1.0" }
                }
            });
            stdin.write_all(format!("{}\n", init_req).as_bytes()).await.map_err(|e| crate::Error::Tool(e.to_string()))?;
            stdin.flush().await.map_err(|e| crate::Error::Tool(e.to_string()))?;
            
            let _ = reader.next_line().await;

            // 2. Initialized notification
            let notif = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
            stdin.write_all(format!("{}\n", notif).as_bytes()).await.map_err(|e| crate::Error::Tool(e.to_string()))?;
            stdin.flush().await.map_err(|e| crate::Error::Tool(e.to_string()))?;

            // 3. Send actual request
            let req = json!({"jsonrpc": "2.0", "id": 2, "method": method});
            stdin.write_all(format!("{}\n", req).as_bytes()).await.map_err(|e| crate::Error::Tool(e.to_string()))?;
            stdin.flush().await.map_err(|e| crate::Error::Tool(e.to_string()))?;

            // 4. Read response
            let mut result = String::new();
            while let Ok(Some(line)) = reader.next_line().await {
                if line.contains("\"id\":2") {
                    result = line;
                    break;
                }
            }

            let _ = child.kill().await;
            
            if result.is_empty() {
                Ok("No response from MCP server.".to_string())
            } else {
                Ok(result)
            }
        })
    }
}
