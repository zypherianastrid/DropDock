use serde_json::{Value, json};

/// Builds an OpenAPI 3.1.0 specification describing DropDock's HTTP Automation, Remote, LocalSend v2,
/// JSON-RPC (`aria2`), and Streamable HTTP MCP endpoints.
pub fn build_openapi_spec(version: &str, port: u16, use_https: bool) -> Value {
    let scheme = if use_https { "https" } else { "http" };
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "DropDock Automation & Remote API",
            "version": version,
            "description": "Headless REST, aria2-compatible JSON-RPC, MCP, LAN pairing, and LocalSend v2 endpoints exposed by DropDock.",
            "license": { "name": "MIT" }
        },
        "servers": [
            { "url": format!("{scheme}://127.0.0.1:{port}"), "description": "Local DropDock server" }
        ],
        "components": {
            "securitySchemes": {
                "bearerAuth": {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "Remote server token or paired device token."
                }
            }
        },
        "paths": {
            "/api/health": {
                "get": {
                    "summary": "Service health check",
                    "responses": { "200": { "description": "Service is running" } }
                }
            },
            "/api/v1/openapi.json": {
                "get": {
                    "summary": "OpenAPI 3.1 schema",
                    "responses": { "200": { "description": "OpenAPI specification JSON" } }
                }
            },
            "/api/downloads": {
                "get": {
                    "summary": "List downloads",
                    "security": [{ "bearerAuth": [] }],
                    "responses": { "200": { "description": "Download list" }, "401": { "description": "Unauthorized" } }
                },
                "post": {
                    "summary": "Add download URL",
                    "security": [{ "bearerAuth": [] }],
                    "requestBody": {
                        "required": true,
                        "content": {
                            "application/json": {
                                "schema": {
                                    "type": "object",
                                    "required": ["url"],
                                    "properties": {
                                        "url": { "type": "string" },
                                        "saveDir": { "type": "string" },
                                        "filename": { "type": "string" },
                                        "connections": { "type": "integer", "minimum": 1, "maximum": 32 },
                                        "expectedSha256": { "type": "string" }
                                    }
                                }
                            }
                        }
                    },
                    "responses": { "201": { "description": "Download created" }, "400": { "description": "Invalid request" } }
                }
            },
            "/api/downloads/{id}/pause": {
                "post": {
                    "summary": "Pause a download",
                    "security": [{ "bearerAuth": [] }],
                    "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "200": { "description": "Paused" } }
                }
            },
            "/api/downloads/{id}/resume": {
                "post": {
                    "summary": "Resume a download",
                    "security": [{ "bearerAuth": [] }],
                    "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "200": { "description": "Resumed" } }
                }
            },
            "/api/downloads/{id}": {
                "delete": {
                    "summary": "Delete a download entry",
                    "security": [{ "bearerAuth": [] }],
                    "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "204": { "description": "Deleted" } }
                }
            },
            "/api/devices": {
                "get": { "summary": "List paired LAN devices", "security": [{ "bearerAuth": [] }], "responses": { "200": { "description": "Paired devices" } } }
            },
            "/api/devices/pair": {
                "post": { "summary": "Pair a device using a 6-digit code", "responses": { "200": { "description": "Paired device token" }, "401": { "description": "Invalid code" } } }
            },
            "/api/devices/discover": {
                "post": { "summary": "Discover DropDock LAN peers", "security": [{ "bearerAuth": [] }], "responses": { "200": { "description": "Discovered peers" } } }
            },
            "/api/devices/send": {
                "post": { "summary": "Push URL to paired device", "security": [{ "bearerAuth": [] }], "responses": { "200": { "description": "URL pushed" } } }
            },
            "/api/handover/send": {
                "post": { "summary": "Send local file to paired device", "security": [{ "bearerAuth": [] }], "responses": { "200": { "description": "Handover record" } } }
            },
            "/api/handover/receive": {
                "post": { "summary": "Receive file handover with SHA-256 verification", "security": [{ "bearerAuth": [] }], "responses": { "201": { "description": "Saved" } } }
            },
            "/api/localsend/v2/info": {
                "get": { "summary": "LocalSend v2 peer descriptor", "responses": { "200": { "description": "LocalSendInfo JSON" } } }
            },
            "/api/localsend/v2/prepare-upload": {
                "post": { "summary": "Prepare LocalSend v2 upload session", "responses": { "200": { "description": "Session ID and file tokens" } } }
            },
            "/api/localsend/v2/upload": {
                "post": {
                    "summary": "Upload file chunk for LocalSend v2 session",
                    "parameters": [
                        { "name": "sessionId", "in": "query", "required": true, "schema": { "type": "string" } },
                        { "name": "fileId", "in": "query", "required": true, "schema": { "type": "string" } },
                        { "name": "token", "in": "query", "required": true, "schema": { "type": "string" } }
                    ],
                    "responses": { "200": { "description": "File saved" }, "403": { "description": "Invalid token" } }
                }
            },
            "/jsonrpc": {
                "post": { "summary": "aria2-compatible JSON-RPC 2.0 endpoint", "security": [{ "bearerAuth": [] }], "responses": { "200": { "description": "JSON-RPC response" } } }
            },
            "/mcp": {
                "post": { "summary": "Model Context Protocol (MCP) JSON-RPC endpoint", "security": [{ "bearerAuth": [] }], "responses": { "200": { "description": "MCP response" } } }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_openapi_31_spec_with_core_routes() {
        let spec = build_openapi_spec("1.6.0", 6800, false);
        assert_eq!(spec["openapi"], "3.1.0");
        assert_eq!(spec["info"]["version"], "1.6.0");
        assert!(spec["paths"]["/api/downloads"].is_object());
        assert!(spec["paths"]["/api/localsend/v2/prepare-upload"].is_object());
        assert!(spec["paths"]["/mcp"].is_object());
    }
}
