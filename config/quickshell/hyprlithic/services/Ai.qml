pragma Singleton
pragma ComponentBehavior: Bound

import qs.modules.common.functions as CF
import qs.modules.common
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import qs.services.ai

/**
 * Basic service to handle LLM chats. Supports Google's and OpenAI's API formats.
 * Supports Gemini and OpenAI models.
 * Limitations:
 * - For now functions only work with Gemini API format
 */
Singleton {
    id: root

    property Component aiMessageComponent: AiMessageData {}
    property Component aiModelComponent: AiModel {}
    property Component geminiApiStrategy: GeminiApiStrategy {}
    property Component openaiApiStrategy: OpenAiApiStrategy {}
    property Component mistralApiStrategy: MistralApiStrategy {}
    property Component anthropicApiStrategy: AnthropicApiStrategy {}
    readonly property string interfaceRole: "interface"
    readonly property string apiKeyEnvVarName: "API_KEY"
    readonly property string oauthScriptPath: `${CF.FileUtils.trimFileProtocol(Directories.scriptPath)}/ai/oauth2_login.py`

    signal responseFinished()

    property string systemPrompt: {
        let prompt = Config.options?.ai?.systemPrompt ?? "";
        for (let key in root.promptSubstitutions) {
            // prompt = prompt.replaceAll(key, root.promptSubstitutions[key]);
            // QML/JS doesn't support replaceAll, so use split/join
            prompt = prompt.split(key).join(root.promptSubstitutions[key]);
        }
        return prompt;
    }
    // property var messages: []
    property var messageIDs: []
    property var messageByID: ({})
    readonly property var apiKeys: KeyringStorage.keyringData?.apiKeys ?? {}
    readonly property var oauthTokens: KeyringStorage.keyringData?.oauthTokens ?? {}
    readonly property var apiKeysLoaded: KeyringStorage.loaded
    function getCredential(model) {
        if (!model || !model.requires_key || model.auth_type === "none") return "";
        const tok = root.oauthTokens?.[model.key_id]?.access_token;
        if (tok && tok.length > 0) return tok;
        return root.apiKeys?.[model.key_id] ?? "";
    }
    readonly property bool currentModelHasApiKey: {
        const model = models[currentModelId];
        if (!model || !model.requires_key || model.auth_type === "none") return true;
        if (!apiKeysLoaded) return false;
        return root.getCredential(model).length > 0;
    }
    property var postResponseHook
    property real temperature: Persistent.states?.ai?.temperature ?? 0.5
    property QtObject tokenCount: QtObject {
        property int input: -1
        property int output: -1
        property int total: -1
    }

    function idForMessage(message) {
        // Generate a unique ID using timestamp and random value
        return Date.now().toString(36) + Math.random().toString(36).substr(2, 8);
    }

    function safeModelName(modelName) {
        return modelName.replace(/:/g, "_").replace(/ /g, "-").replace(/\//g, "-")
    }

    property list<var> defaultPrompts: []
    property list<var> userPrompts: []
    property list<var> promptFiles: [...defaultPrompts, ...userPrompts]
    property list<var> savedChats: []

    property var promptSubstitutions: {
        "{DISTRO}": SystemInfo.distroName,
        "{DATETIME}": `${DateTime.time}, ${DateTime.collapsedCalendarFormat}`,
        "{WINDOWCLASS}": ToplevelManager.activeToplevel?.appId ?? "Unknown",
        "{DE}": `${SystemInfo.desktopEnvironment} (${SystemInfo.windowingSystem})` 
    }

    // Gemini: https://ai.google.dev/gemini-api/docs/function-calling
    // OpenAI: https://platform.openai.com/docs/guides/function-calling
    property string currentTool: Config?.options.ai.tool ?? "search"
    property var tools: {
        "gemini": {
            "functions": [{"functionDeclarations": [
                {
                    "name": "switch_to_search_mode",
                    "description": "Search the web",
                },
                {
                    "name": "get_shell_config",
                    "description": "Get the desktop shell config file contents",
                },
                {
                    "name": "set_shell_config",
                    "description": "Set a field in the desktop graphical shell config file. Must only be used after `get_shell_config`.",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "key": {
                                "type": "string",
                                "description": "The key to set, e.g. `bar.borderless`. MUST NOT BE GUESSED, use `get_shell_config` to see what keys are available before setting.",
                            },
                            "value": {
                                "type": "string",
                                "description": "The value to set, e.g. `true`"
                            }
                        },
                        "required": ["key", "value"]
                    }
                },
                {
                    "name": "run_shell_command",
                    "description": "Run a shell command in bash and get its output. Use this only for quick commands that don't require user interaction. For commands that require interaction, ask the user to run manually instead.",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "command": {
                                "type": "string",
                                "description": "The bash command to run",
                            },
                        },
                        "required": ["command"]
                    }
                },
            ]}],
            "search": [{
                "google_search": {}
            }],
            "none": []
        },
        "openai": {
            "functions": [
                {
                    "type": "function",
                    "function": {
                        "name": "get_shell_config",
                        "description": "Get the desktop shell config file contents",
                        "parameters": {}
                    },
                },
                {
                    "type": "function",
                    "function": {
                        "name": "set_shell_config",
                        "description": "Set a field in the desktop graphical shell config file. Must only be used after `get_shell_config`.",
                        "parameters": {
                            "type": "object",
                            "properties": {
                                "key": {
                                    "type": "string",
                                    "description": "The key to set, e.g. `bar.borderless`. MUST NOT BE GUESSED, use `get_shell_config` to see what keys are available before setting.",
                                },
                                "value": {
                                    "type": "string",
                                    "description": "The value to set, e.g. `true`"
                                }
                            },
                            "required": ["key", "value"]
                        }
                    }
                },
                {
                    "type": "function",
                    "function": {
                        "name": "run_shell_command",
                        "description": "Run a shell command in bash and get its output. Use this only for quick commands that don't require user interaction. For commands that require interaction, ask the user to run manually instead.",
                        "parameters": {
                            "type": "object",
                            "properties": {
                                "command": {
                                    "type": "string",
                                    "description": "The bash command to run",
                                },
                            },
                            "required": ["command"]
                        }
                    },
                },
            ],
            "search": [],
            "none": [],
        },
        "mistral": {
            "functions": [
                {
                    "type": "function",
                    "function": {
                        "name": "get_shell_config",
                        "description": "Get the desktop shell config file contents",
                        "parameters": {}
                    },
                },
                {
                    "type": "function",
                    "function": {
                        "name": "set_shell_config",
                        "description": "Set a field in the desktop graphical shell config file. Must only be used after `get_shell_config`.",
                        "parameters": {
                            "type": "object",
                            "properties": {
                                "key": {
                                    "type": "string",
                                    "description": "The key to set, e.g. `bar.borderless`. MUST NOT BE GUESSED, use `get_shell_config` to see what keys are available before setting.",
                                },
                                "value": {
                                    "type": "string",
                                    "description": "The value to set, e.g. `true`"
                                }
                            },
                            "required": ["key", "value"]
                        }
                    }
                },
                {
                    "type": "function",
                    "function": {
                        "name": "run_shell_command",
                        "description": "Run a shell command in bash and get its output. Use this only for quick commands that don't require user interaction. For commands that require interaction, ask the user to run manually instead.",
                        "parameters": {
                            "type": "object",
                            "properties": {
                                "command": {
                                    "type": "string",
                                    "description": "The bash command to run",
                                },
                            },
                            "required": ["command"]
                        }
                    },
                },
            ],
            "search": [],
            "none": [],
        },
        "anthropic": {
            "functions": [],
            "search": [],
            "none": [],
        }
    }
    property list<var> availableTools: Object.keys(root.tools[models[currentModelId]?.api_format])
    property var toolDescriptions: {
        "functions": Translation.tr("Commands, edit configs, search.\nTakes an extra turn to switch to search mode if that's needed"),
        "search": Translation.tr("Gives the model search capabilities (immediately)"),
        "none": Translation.tr("Disable tools")
    }

    // Model properties:
    // - name: Name of the model
    // - icon: Icon name of the model
    // - description: Description of the model
    // - endpoint: Endpoint of the model
    // - model: Model name of the model
    // - requires_key: Whether the model requires an API key
    // - key_id: The identifier of the API key. Use the same identifier for models that can be accessed with the same key.
    // - key_get_link: Link to get an API key
    // - key_get_description: Description of pricing and how to get an API key
    // - api_format: The API format of the model. Can be "openai" or "gemini". Default is "openai".
    // - extraParams: Extra parameters to be passed to the model. This is a JSON object.
    property var models: Config.options.policies.ai === 2 ? {} : {
        "gemini-2.5-flash": aiModelComponent.createObject(this, {
            "name": "Gemini 2.5 Flash",
            "icon": "google-gemini-symbolic",
            "description": Translation.tr("Online | Google's model\nNewer model that's slower than its predecessor but should deliver higher quality answers"),
            "homepage": "https://aistudio.google.com",
            "endpoint": "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:streamGenerateContent",
            "model": "gemini-2.5-flash",
            "requires_key": true,
            "key_id": "gemini",
            "key_get_link": "https://aistudio.google.com/app/apikey",
            "key_get_description": Translation.tr("**Pricing**: free. Data used for training.\n\n**Instructions**: Log into Google account, allow AI Studio to create Google Cloud project or whatever it asks, go back and click Get API key"),
            "api_format": "gemini",
        }),
        "gemini-3-flash": aiModelComponent.createObject(this, {
            "name": "Gemini 3 Flash",
            "icon": "google-gemini-symbolic",
            "description": Translation.tr("Online | Google's model\nPro-level intelligence at the speed and pricing of Flash."),
            "homepage": "https://aistudio.google.com",
            "endpoint": "https://generativelanguage.googleapis.com/v1beta/models/gemini-3-flash-preview:streamGenerateContent",
            "model": "gemini-3-flash-preview",
            "requires_key": true,
            "key_id": "gemini",
            "key_get_link": "https://aistudio.google.com/app/apikey",
            "key_get_description": Translation.tr("**Pricing**: free. Data used for training.\n\n**Instructions**: Log into Google account, allow AI Studio to create Google Cloud project or whatever it asks, go back and click Get API key"),
            "api_format": "gemini",
        }),
        "mistral-medium-latest": aiModelComponent.createObject(this, {
            "name": "Mistral Medium Latest",
            "icon": "mistral-symbolic",
            "description": Translation.tr("Online | %1's model | Delivers fast, responsive and well-formatted answers. Disadvantages: not very eager to do stuff; might make up unknown function calls").arg("Mistral"),
            "homepage": "https://mistral.ai",
            "endpoint": "https://api.mistral.ai/v1/chat/completions",
            "model": "mistral-medium-latest",
            "requires_key": true,
            "key_id": "mistral",
            "key_get_link": "https://console.mistral.ai/api-keys",
            "key_get_description": Translation.tr("**Instructions**: Log into Mistral account, go to Keys on the sidebar, click Create new key"),
            "api_format": "mistral",
        }),
        "mistral-small-2603": aiModelComponent.createObject(this, {
            "name": "Mistral Small 4",
            "icon": "mistral-symbolic",
            "description": Translation.tr("Online | %1's model | Delivers fast, responsive and well-formatted answers. Disadvantages: not very eager to do stuff; might make up unknown function calls").arg("Mistral"),
            "homepage": "https://mistral.ai",
            "endpoint": "https://api.mistral.ai/v1/chat/completions",
            "model": "mistral-small-2603",
            "requires_key": true,
            "key_id": "mistral",
            "key_get_link": "https://console.mistral.ai/api-keys",
            "key_get_description": Translation.tr("**Instructions**: Log into Mistral account, go to Keys on the sidebar, click Create new key"),
            "api_format": "mistral",
        }),
        "gpt-4o": aiModelComponent.createObject(this, {
            "name": "GPT-4o",
            "icon": "openai-symbolic",
            "description": Translation.tr("Online | OpenAI's flagship multimodal model"),
            "homepage": "https://platform.openai.com",
            "endpoint": "https://api.openai.com/v1/chat/completions",
            "model": "gpt-4o",
            "requires_key": true,
            "key_id": "openai",
            "key_get_link": "https://platform.openai.com/api-keys",
            "key_get_description": Translation.tr("**Instructions**: Sign in to OpenAI Platform -> API Keys -> Create new secret key"),
            "api_format": "openai",
            "auth_type": "bearer",
        }),
        "gpt-4.1": aiModelComponent.createObject(this, {
            "name": "GPT-4.1",
            "icon": "openai-symbolic",
            "description": Translation.tr("Online | OpenAI's latest coding & reasoning model"),
            "homepage": "https://platform.openai.com",
            "endpoint": "https://api.openai.com/v1/chat/completions",
            "model": "gpt-4.1",
            "requires_key": true,
            "key_id": "openai",
            "key_get_link": "https://platform.openai.com/api-keys",
            "key_get_description": Translation.tr("**Instructions**: Sign in to OpenAI Platform -> API Keys -> Create new secret key"),
            "api_format": "openai",
            "auth_type": "bearer",
        }),
        "o3-mini": aiModelComponent.createObject(this, {
            "name": "o3-mini",
            "icon": "openai-symbolic",
            "description": Translation.tr("Online | OpenAI's fast reasoning model"),
            "homepage": "https://platform.openai.com",
            "endpoint": "https://api.openai.com/v1/chat/completions",
            "model": "o3-mini",
            "requires_key": true,
            "key_id": "openai",
            "key_get_link": "https://platform.openai.com/api-keys",
            "key_get_description": Translation.tr("**Instructions**: Sign in to OpenAI Platform -> API Keys -> Create new secret key"),
            "api_format": "openai",
            "auth_type": "bearer",
        }),
        "claude-sonnet-4": aiModelComponent.createObject(this, {
            "name": "Claude Sonnet 4",
            "icon": "anthropic-symbolic",
            "description": Translation.tr("Online | Anthropic's balanced coding & reasoning model"),
            "homepage": "https://console.anthropic.com",
            "endpoint": "https://api.anthropic.com/v1/messages",
            "model": "claude-sonnet-4-20250514",
            "requires_key": true,
            "key_id": "anthropic",
            "key_get_link": "https://console.anthropic.com/settings/keys",
            "key_get_description": Translation.tr("**Instructions**: Log into Anthropic Console -> API Keys -> Create Key"),
            "api_format": "anthropic",
            "auth_type": "api_key",
        }),
        "claude-3-5-haiku": aiModelComponent.createObject(this, {
            "name": "Claude 3.5 Haiku",
            "icon": "anthropic-symbolic",
            "description": Translation.tr("Online | Anthropic's fast, lightweight model"),
            "homepage": "https://console.anthropic.com",
            "endpoint": "https://api.anthropic.com/v1/messages",
            "model": "claude-3-5-haiku-latest",
            "requires_key": true,
            "key_id": "anthropic",
            "key_get_link": "https://console.anthropic.com/settings/keys",
            "key_get_description": Translation.tr("**Instructions**: Log into Anthropic Console -> API Keys -> Create Key"),
            "api_format": "anthropic",
            "auth_type": "api_key",
        }),
        "openrouter-auto": aiModelComponent.createObject(this, {
            "name": "OpenRouter Auto",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | OpenRouter gateway (supports OAuth2 PKCE or API key)"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "openrouter/auto",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-free": aiModelComponent.createObject(this, {
            "name": "OpenRouter Free Router",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | Auto-routes to available free models on OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "openrouter/free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-gemma-4-31b": aiModelComponent.createObject(this, {
            "name": "Gemma 4 31B (Free)",
            "icon": "google-gemini-symbolic",
            "description": Translation.tr("Online | Free Google Gemma 4 31B via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "google/gemma-4-31b-it:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-gemma-4-26b": aiModelComponent.createObject(this, {
            "name": "Gemma 4 26B A4B (Free)",
            "icon": "google-gemini-symbolic",
            "description": Translation.tr("Online | Free Google Gemma 4 26B MoE via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "google/gemma-4-26b-a4b-it:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-nemotron-ultra": aiModelComponent.createObject(this, {
            "name": "Nemotron 3 Ultra 550B (Free)",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | Free NVIDIA Nemotron 3 Ultra 550B via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "nvidia/nemotron-3-ultra-550b-a55b:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-nemotron-super-vl": aiModelComponent.createObject(this, {
            "name": "Nemotron 3.5 Super VL (Free)",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | Free NVIDIA Nemotron 3.5 Super VL via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "nvidia/nemotron-3.5-super-vl:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-nemotron-lightning": aiModelComponent.createObject(this, {
            "name": "Nemotron 3.5 Lightning (Free)",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | Free fast NVIDIA Nemotron 3.5 Lightning via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "nvidia/nemotron-3.5-lightning:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-nemotron-nano": aiModelComponent.createObject(this, {
            "name": "Nemotron 3 Nano Omni (Free)",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | Free NVIDIA Nemotron 3 Nano Omni reasoning via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-muse-ember": aiModelComponent.createObject(this, {
            "name": "Meta Muse Ember 1.1 (Free)",
            "icon": "meta-symbolic",
            "description": Translation.tr("Online | Free Meta Muse Ember 1.1 via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "meta/muse-ember-1.1:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-lfm3": aiModelComponent.createObject(this, {
            "name": "Liquid LFM3-1.7B (Free)",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | Free LiquidAI LFM3-1.7B via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "liquid/lfm-3-1.7b:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-flint": aiModelComponent.createObject(this, {
            "name": "Recursive Flint 1.1 (Free)",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | Free Recursive Flint 1.1 via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "recursive/flint-v1.1:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-particle-1": aiModelComponent.createObject(this, {
            "name": "Particle-1 (Free)",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | Free Particle AI Particle-1 via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "particle-ai/particle-1:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "openrouter-scaledown-toolcall": aiModelComponent.createObject(this, {
            "name": "ScaleDown Toolcall (Free)",
            "icon": "openrouter-symbolic",
            "description": Translation.tr("Online | Free ScaleDown Toolcall via OpenRouter"),
            "homepage": "https://openrouter.ai",
            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
            "model": "scaledown/toolcall:free",
            "requires_key": true,
            "key_id": "openrouter",
            "key_get_link": "https://openrouter.ai/keys",
            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
            "api_format": "openai",
            "auth_type": "oauth2_pkce",
            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
            "oauth_config": ({
                "provider": "OpenRouter",
                "auth_url": "https://openrouter.ai/auth",
                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                "token_form": false
            }),
        }),
        "pollinations-openai": aiModelComponent.createObject(this, {
            "name": "Pollinations OpenAI (Free, No Key)",
            "icon": "openai-symbolic",
            "description": Translation.tr("Online | 100% free zero-auth model via Pollinations.ai"),
            "homepage": "https://pollinations.ai",
            "endpoint": "https://text.pollinations.ai/openai",
            "model": "openai",
            "requires_key": false,
            "auth_type": "none",
            "api_format": "openai",
        }),
        "pollinations-deepseek": aiModelComponent.createObject(this, {
            "name": "Pollinations DeepSeek R1 (Free, No Key)",
            "icon": "deepseek-symbolic",
            "description": Translation.tr("Online | 100% free zero-auth DeepSeek reasoning via Pollinations.ai"),
            "homepage": "https://pollinations.ai",
            "endpoint": "https://text.pollinations.ai/openai",
            "model": "deepseek-reasoning",
            "requires_key": false,
            "auth_type": "none",
            "api_format": "openai",
        }),
        "pollinations-mistral": aiModelComponent.createObject(this, {
            "name": "Pollinations Mistral (Free, No Key)",
            "icon": "mistral-symbolic",
            "description": Translation.tr("Online | 100% free zero-auth Mistral via Pollinations.ai"),
            "homepage": "https://pollinations.ai",
            "endpoint": "https://text.pollinations.ai/openai",
            "model": "mistral",
            "requires_key": false,
            "auth_type": "none",
            "api_format": "openai",
        }),
        "pollinations-qwen-coder": aiModelComponent.createObject(this, {
            "name": "Pollinations Qwen Coder (Free, No Key)",
            "icon": "qwen-symbolic",
            "description": Translation.tr("Online | 100% free zero-auth Qwen Coder via Pollinations.ai"),
            "homepage": "https://pollinations.ai",
            "endpoint": "https://text.pollinations.ai/openai",
            "model": "qwen-coder",
            "requires_key": false,
            "auth_type": "none",
            "api_format": "openai",
        }),
        "gh-models-gpt-4o": aiModelComponent.createObject(this, {
            "name": "GitHub Models GPT-4o (Free Tier)",
            "icon": "github-symbolic",
            "description": Translation.tr("Online | Free-tier GPT-4o via GitHub Models (use GitHub PAT with /token)"),
            "homepage": "https://github.com/marketplace/models",
            "endpoint": "https://models.inference.ai.azure.com/chat/completions",
            "model": "gpt-4o",
            "requires_key": true,
            "key_id": "github_models",
            "key_get_link": "https://github.com/settings/tokens",
            "key_get_description": Translation.tr("**Instructions**: Create a GitHub Personal Access Token (no special scopes needed for GitHub Models) and set it with `/token`"),
            "api_format": "openai",
            "auth_type": "bearer",
        }),
        "gh-models-deepseek-r1": aiModelComponent.createObject(this, {
            "name": "GitHub Models DeepSeek R1 (Free Tier)",
            "icon": "deepseek-symbolic",
            "description": Translation.tr("Online | Free-tier DeepSeek R1 via GitHub Models (use GitHub PAT with /token)"),
            "homepage": "https://github.com/marketplace/models",
            "endpoint": "https://models.inference.ai.azure.com/chat/completions",
            "model": "DeepSeek-R1",
            "requires_key": true,
            "key_id": "github_models",
            "key_get_link": "https://github.com/settings/tokens",
            "key_get_description": Translation.tr("**Instructions**: Create a GitHub Personal Access Token and set it with `/token`"),
            "api_format": "openai",
            "auth_type": "bearer",
        }),
        "cerebras-llama-3.3-70b": aiModelComponent.createObject(this, {
            "name": "Cerebras Llama 3.3 70B (Free Tier)",
            "icon": "meta-symbolic",
            "description": Translation.tr("Online | Ultra-fast free-tier Llama 3.3 70B on Cerebras"),
            "homepage": "https://cloud.cerebras.ai",
            "endpoint": "https://api.cerebras.ai/v1/chat/completions",
            "model": "llama-3.3-70b",
            "requires_key": true,
            "key_id": "cerebras",
            "key_get_link": "https://cloud.cerebras.ai",
            "key_get_description": Translation.tr("**Instructions**: Sign in to Cerebras Cloud -> API Keys -> Create key"),
            "api_format": "openai",
            "auth_type": "api_key",
        }),
        "sambanova-llama-3.3-70b": aiModelComponent.createObject(this, {
            "name": "SambaNova Llama 3.3 70B (Free Tier)",
            "icon": "meta-symbolic",
            "description": Translation.tr("Online | Fast free-tier Llama 3.3 70B on SambaNova Cloud"),
            "homepage": "https://cloud.sambanova.ai",
            "endpoint": "https://api.sambanova.ai/v1/chat/completions",
            "model": "Meta-Llama-3.3-70B-Instruct",
            "requires_key": true,
            "key_id": "sambanova",
            "key_get_link": "https://cloud.sambanova.ai/apis",
            "key_get_description": Translation.tr("**Instructions**: Sign in to SambaNova Cloud -> APIs -> Create API key"),
            "api_format": "openai",
            "auth_type": "api_key",
        }),
        "copilot-gpt-4o": aiModelComponent.createObject(this, {
            "name": "Copilot GPT-4o",
            "icon": "github-symbolic",
            "description": Translation.tr("Online | GitHub Copilot (OAuth2 Device Flow)"),
            "homepage": "https://github.com/features/copilot",
            "endpoint": "https://api.githubcopilot.com/chat/completions",
            "model": "gpt-4o",
            "requires_key": true,
            "key_id": "github_copilot",
            "key_get_link": "https://github.com/login/device",
            "key_get_description": Translation.tr("**OAuth2 Device Flow**: Run `/oauth` to sign in with your GitHub Copilot account"),
            "api_format": "openai",
            "auth_type": "oauth2_device",
            "extra_headers": ({ "Copilot-Integration-Id": "vscode-chat", "Editor-Version": "vscode/1.95.0" }),
            "oauth_config": ({
                "provider": "GitHub Copilot",
                "device_code_url": "https://github.com/login/device/code",
                "token_url": "https://github.com/login/oauth/access_token",
                "exchange_url": "https://api.github.com/copilot_internal/v2/token",
                "client_id": "Iv1.b507a08c87ecfe98",
                "scopes": "read:user"
            }),
        }),
        "groq-llama-3.3-70b": aiModelComponent.createObject(this, {
            "name": "Groq Llama 3.3 70B",
            "icon": "groq-symbolic",
            "description": Translation.tr("Online | Ultra-fast Llama 3.3 70B on Groq"),
            "homepage": "https://console.groq.com",
            "endpoint": "https://api.groq.com/openai/v1/chat/completions",
            "model": "llama-3.3-70b-versatile",
            "requires_key": true,
            "key_id": "groq",
            "key_get_link": "https://console.groq.com/keys",
            "key_get_description": Translation.tr("**Pricing**: generous free tier.\n\n**Instructions**: Sign in to Groq Console -> API Keys -> Create API Key"),
            "api_format": "openai",
            "auth_type": "api_key",
        }),
        "groq-llama-3.1-8b": aiModelComponent.createObject(this, {
            "name": "Groq Llama 3.1 8B Instant",
            "icon": "groq-symbolic",
            "description": Translation.tr("Online | Ultra-fast free-tier Llama 3.1 8B on Groq"),
            "homepage": "https://console.groq.com",
            "endpoint": "https://api.groq.com/openai/v1/chat/completions",
            "model": "llama-3.1-8b-instant",
            "requires_key": true,
            "key_id": "groq",
            "key_get_link": "https://console.groq.com/keys",
            "key_get_description": Translation.tr("**Pricing**: generous free tier.\n\n**Instructions**: Sign in to Groq Console -> API Keys -> Create API Key"),
            "api_format": "openai",
            "auth_type": "api_key",
        }),
        "groq-qwen3-32b": aiModelComponent.createObject(this, {
            "name": "Groq Qwen 3 32B",
            "icon": "groq-symbolic",
            "description": Translation.tr("Online | Free-tier Qwen 3 32B on Groq"),
            "homepage": "https://console.groq.com",
            "endpoint": "https://api.groq.com/openai/v1/chat/completions",
            "model": "qwen/qwen3-32b",
            "requires_key": true,
            "key_id": "groq",
            "key_get_link": "https://console.groq.com/keys",
            "key_get_description": Translation.tr("**Pricing**: generous free tier.\n\n**Instructions**: Sign in to Groq Console -> API Keys -> Create API Key"),
            "api_format": "openai",
            "auth_type": "api_key",
        }),
        "deepseek-chat": aiModelComponent.createObject(this, {
            "name": "DeepSeek V3",
            "icon": "deepseek-symbolic",
            "description": Translation.tr("Online | DeepSeek V3 chat model"),
            "homepage": "https://platform.deepseek.com",
            "endpoint": "https://api.deepseek.com/v1/chat/completions",
            "model": "deepseek-chat",
            "requires_key": true,
            "key_id": "deepseek",
            "key_get_link": "https://platform.deepseek.com/api_keys",
            "key_get_description": Translation.tr("**Instructions**: Log into DeepSeek Platform -> API Keys -> Create new key"),
            "api_format": "openai",
            "auth_type": "api_key",
        }),
        "deepseek-reasoner": aiModelComponent.createObject(this, {
            "name": "DeepSeek R1",
            "icon": "deepseek-symbolic",
            "description": Translation.tr("Online | DeepSeek R1 reasoning model"),
            "homepage": "https://platform.deepseek.com",
            "endpoint": "https://api.deepseek.com/v1/chat/completions",
            "model": "deepseek-reasoner",
            "requires_key": true,
            "key_id": "deepseek",
            "key_get_link": "https://platform.deepseek.com/api_keys",
            "key_get_description": Translation.tr("**Instructions**: Log into DeepSeek Platform -> API Keys -> Create new key"),
            "api_format": "openai",
            "auth_type": "api_key",
        }),
        "grok-3-mini": aiModelComponent.createObject(this, {
            "name": "Grok 3 Mini",
            "icon": "xai-symbolic",
            "description": Translation.tr("Online | xAI's fast Grok 3 Mini model"),
            "homepage": "https://console.x.ai",
            "endpoint": "https://api.x.ai/v1/chat/completions",
            "model": "grok-3-mini",
            "requires_key": true,
            "key_id": "xai",
            "key_get_link": "https://console.x.ai",
            "key_get_description": Translation.tr("**Instructions**: Log into xAI Console -> API Keys -> Create key"),
            "api_format": "openai",
            "auth_type": "api_key",
        }),
    }
    property var modelList: Object.keys(root.models)
    property var currentModelId: {
        const saved = Persistent.states?.ai?.model;
        if (saved === "mistral-medium-3") return "mistral-medium-latest";
        if (saved === "mistral-small") return "mistral-small-2603";
        return (saved && models[saved]) ? saved : modelList[0];
    }

    property var apiStrategies: {
        "openai": openaiApiStrategy.createObject(this),
        "gemini": geminiApiStrategy.createObject(this),
        "mistral": mistralApiStrategy.createObject(this),
        "anthropic": anthropicApiStrategy.createObject(this),
    }
    property ApiStrategy currentApiStrategy: apiStrategies[models[currentModelId]?.api_format || "openai"]

    function addUserModels() {
        (Config?.options.ai?.extraModels ?? []).forEach(model => {
            const safeModelName = root.safeModelName(model["model"]);
            root.addModel(safeModelName, model)
        });
    }

    Connections {
        target: Config
        function onReadyChanged() {
            if (!Config.ready) return;
            root.addUserModels()
        }
    }

    property string requestScriptFilePath: "/tmp/quickshell/ai/request.sh"
    property string pendingFilePath: ""

    Component.onCompleted: {
        if (Persistent.states?.ai?.model === "mistral-medium-3") {
            Persistent.states.ai.model = "mistral-medium-latest";
        }
        setModel(currentModelId, false, false); // Do necessary setup for model
        root.addUserModels() // Config onReadyChanged above might not fire if config is loaded before this service
    }

    function guessModelLogo(model) {
        const lower = model.toLowerCase();
        if (lower.includes("llama")) return "ollama-symbolic";
        if (lower.includes("gemma")) return "google-gemini-symbolic";
        if (lower.includes("deepseek")) return "deepseek-symbolic";
        if (lower.includes("mistral") || lower.includes("mixtral") || lower.includes("ministral") || lower.includes("codestral")) return "mistral-symbolic";
        if (lower.includes("qwen")) return "spark-symbolic";
        if (/^phi\d*:/i.test(model) || lower.includes("phi")) return "microsoft-symbolic";
        return "spark-symbolic";
    }

    function guessModelName(model) {
        const replaced = model.replace(/-/g, ' ').replace(/:/g, ' ');
        let words = replaced.split(' ');
        words[words.length - 1] = words[words.length - 1].replace(/(\d+)b$/, (_, num) => `${num}B`)
        words = words.map((word) => {
            return (word.charAt(0).toUpperCase() + word.slice(1))
        });
        if (words[words.length - 1] === "Latest") words.pop();
        else words[words.length - 1] = `(${words[words.length - 1]})`; // Surround the last word with square brackets
        const result = words.join(' ');
        return result;
    }

    function addModel(modelName, data) {
        root.models = Object.assign({}, root.models, {
            [modelName]: aiModelComponent.createObject(this, data)
        });
    }

    Process {
        id: getOllamaModels
        running: true
        command: ["bash", "-c", `${Directories.scriptPath}/ai/show-installed-ollama-models.sh`.replace(/file:\/\//, "")]
        stdout: SplitParser {
            onRead: data => {
                try {
                    if (data.length === 0) return;
                    const dataJson = JSON.parse(data);
                    root.modelList = [...root.modelList, ...dataJson];
                    dataJson.forEach(model => {
                        const safeModelName = root.safeModelName(model);
                        root.addModel(safeModelName, {
                            "name": guessModelName(model),
                            "icon": guessModelLogo(model),
                            "description": Translation.tr("Local Ollama model | %1").arg(model),
                            "homepage": `https://ollama.com/library/${model}`,
                            "endpoint": "http://localhost:11434/v1/chat/completions",
                            "model": model,
                            "requires_key": false,
                            "extraParams": {
                                "options": {
                                    "num_ctx": Config?.options?.ai?.ollamaNumCtx ?? 32768
                                }
                            }
                        })
                    });

                    root.modelList = Object.keys(root.models);

                } catch (e) {
                    console.log("Could not fetch Ollama models:", e);
                }
            }
        }
    }

    Process {
        id: getVllmModels
        running: true
        command: ["bash", "-c", `${Directories.scriptPath}/ai/show-running-vllm-models.sh "${Config?.options?.ai?.vllmEndpoint ?? "http://localhost:8000"}"`.replace(/file:\/\//, "")]
        stdout: SplitParser {
            onRead: data => {
                try {
                    if (data.length === 0) return;
                    const dataJson = JSON.parse(data);
                    const vllmBase = (Config?.options?.ai?.vllmEndpoint ?? "http://localhost:8000").replace(/\/+$/, '');
                    dataJson.forEach(model => {
                        const safeModelName = root.safeModelName("vllm-" + model);
                        const cleanModel = model.includes('/') ? model.split('/').pop() : model;
                        root.addModel(safeModelName, {
                            "name": `vLLM: ${guessModelName(cleanModel)}`,
                            "icon": guessModelLogo(model),
                            "description": Translation.tr("Local vLLM model | %1").arg(model),
                            "homepage": "https://docs.vllm.ai",
                            "endpoint": `${vllmBase}/v1/chat/completions`,
                            "model": model,
                            "requires_key": false,
                        });
                    });

                    root.modelList = Object.keys(root.models);

                } catch (e) {
                    console.log("Could not fetch vLLM models:", e);
                }
            }
        }
    }

    Process {
        id: getOpenRouterFreeModels
        running: Config.options.policies.ai !== 2
        command: ["python3", "-c", "import json, urllib.request; d=json.load(urllib.request.urlopen('https://openrouter.ai/api/v1/models', timeout=10))['data']; print(json.dumps([{'id':m['id'],'name':m['name']} for m in d if m['id'].endswith(':free') and 'lyria' not in m['id']]))"]
        stdout: SplitParser {
            onRead: data => {
                try {
                    if (data.length === 0) return;
                    const items = JSON.parse(data);
                    const existingIds = new Set(Object.values(root.models).map(m => m.model));
                    items.forEach(item => {
                        if (existingIds.has(item.id)) return;
                        const safeId = "openrouter-" + root.safeModelName(item.id);
                        root.addModel(safeId, {
                            "name": item.name,
                            "icon": root.guessModelLogo(item.id),
                            "description": Translation.tr("Online | Free model via OpenRouter (%1)").arg(item.id),
                            "homepage": "https://openrouter.ai",
                            "endpoint": "https://openrouter.ai/api/v1/chat/completions",
                            "model": item.id,
                            "requires_key": true,
                            "key_id": "openrouter",
                            "key_get_link": "https://openrouter.ai/keys",
                            "key_get_description": Translation.tr("**OAuth2**: Run `/oauth` to sign in via browser, or paste an API key with `/key`"),
                            "api_format": "openai",
                            "auth_type": "oauth2_pkce",
                            "extra_headers": ({ "HTTP-Referer": "https://github.com/Hyprlithic", "X-Title": "Hyprlithic" }),
                            "oauth_config": ({
                                "provider": "OpenRouter",
                                "auth_url": "https://openrouter.ai/auth",
                                "token_url": "https://openrouter.ai/api/v1/auth/keys",
                                "token_form": false
                            }),
                        });
                    });
                    root.modelList = Object.keys(root.models);
                } catch (e) {
                    console.log("Could not fetch OpenRouter free models:", e);
                }
            }
        }
    }

    function refreshLocalModels() {
        getOllamaModels.running = false;
        getOllamaModels.running = true;
        getVllmModels.running = false;
        getVllmModels.running = true;
    }

    Process {
        id: getDefaultPrompts
        running: true
        command: ["ls", "-1", Directories.defaultAiPrompts]
        stdout: StdioCollector {
            onStreamFinished: {
                if (text.length === 0) return;
                root.defaultPrompts = text.split("\n")
                    .filter(fileName => fileName.endsWith(".md") || fileName.endsWith(".txt"))
                    .map(fileName => `${Directories.defaultAiPrompts}/${fileName}`)
            }
        }
    }

    Process {
        id: getUserPrompts
        running: true
        command: ["ls", "-1", Directories.userAiPrompts]
        stdout: StdioCollector {
            onStreamFinished: {
                if (text.length === 0) return;
                root.userPrompts = text.split("\n")
                    .filter(fileName => fileName.endsWith(".md") || fileName.endsWith(".txt"))
                    .map(fileName => `${Directories.userAiPrompts}/${fileName}`)
            }
        }
    }

    Process {
        id: getSavedChats
        running: true
        command: ["ls", "-1", Directories.aiChats]
        stdout: StdioCollector {
            onStreamFinished: {
                if (text.length === 0) return;
                root.savedChats = text.split("\n")
                    .filter(fileName => fileName.endsWith(".json"))
                    .map(fileName => `${Directories.aiChats}/${fileName}`)
            }
        }
    }

    FileView {
        id: promptLoader
        watchChanges: false;
        onLoadedChanged: {
            if (!promptLoader.loaded) return;
            Config.options.ai.systemPrompt = promptLoader.text();
            root.addMessage(Translation.tr("Loaded the following system prompt\n\n---\n\n%1").arg(Config.options.ai.systemPrompt), root.interfaceRole);
        }
    }

    function printPrompt() {
        root.addMessage(Translation.tr("The current system prompt is\n\n---\n\n%1").arg(Config.options.ai.systemPrompt), root.interfaceRole);
    }

    function loadPrompt(filePath) {
        promptLoader.path = "" // Unload
        promptLoader.path = filePath; // Load
        promptLoader.reload();
    }

    function addMessage(message, role, localFilePath = "") {
        if (message.length === 0) return;
        const aiMessage = aiMessageComponent.createObject(root, {
            "role": role,
            "content": message,
            "rawContent": message,
            "localFilePath": localFilePath,
            "thinking": false,
            "done": true,
        });
        const id = idForMessage(aiMessage);
        root.messageIDs = [...root.messageIDs, id];
        root.messageByID[id] = aiMessage;
        return aiMessage;
    }

    function removeMessage(index) {
        if (index < 0 || index >= messageIDs.length) return;
        const id = root.messageIDs[index];
        root.messageIDs.splice(index, 1);
        root.messageIDs = [...root.messageIDs];
        delete root.messageByID[id];
    }

    function addApiKeyAdvice(model) {
        const isOAuth = model.auth_type === "oauth2_pkce" || model.auth_type === "oauth2_device";
        if (isOAuth) {
            root.addMessage(
                Translation.tr('To authenticate **%1**, run `%2` to sign in with OAuth2, or set an API key/token with `%3`.\n\n**Link**: %4\n\n%5')
                    .arg(model.name).arg("/oauth").arg("/key").arg(model.key_get_link).arg(model.key_get_description ?? ""),
                Ai.interfaceRole
            );
            return;
        }
        root.addMessage(
            Translation.tr('To set an API key or token, pass it with the %4 command\n\nTo view it, pass "get" with the command<br/>\n\n### For %1:\n\n**Link**: %2\n\n%3')
                .arg(model.name).arg(model.key_get_link).arg(model.key_get_description ?? Translation.tr("<i>No further instruction provided</i>")).arg("/key"), 
            Ai.interfaceRole
        );
    }

    function getModel() {
        return models[currentModelId] ?? models[modelList[0]];
    }

    function setModel(modelId, feedback = true, setPersistentState = true) {
        if (!modelId) modelId = ""
        // Find the real model ID case-insensitively.
        const matchedModelId = modelList.find(id => id.toLowerCase() === modelId.toLowerCase())
        if (matchedModelId !== undefined) {
            modelId = matchedModelId
            const model = models[modelId]
            // See if policy prevents online models
            if (Config.options.policies.ai === 2 && !model.endpoint.includes("localhost")) {
                root.addMessage(
                    Translation.tr("Online models disallowed\n\nControlled by `policies.ai` config option"),
                    root.interfaceRole
                );
                return;
            }
            if (setPersistentState) Persistent.states.ai.model = modelId;
            if (feedback) root.addMessage(Translation.tr("Model set to %1").arg(model.name), root.interfaceRole);
            if (model.requires_key && model.auth_type !== "none") {
                // If key/token not there show advice
                if (root.apiKeysLoaded && root.getCredential(model).length === 0) {
                    root.addApiKeyAdvice(model)
                }
            }
        } else {
            if (feedback) root.addMessage(Translation.tr("Invalid model. Supported: \n```\n") + modelList.join("\n```\n```\n"), Ai.interfaceRole) + "\n```"
        }
    }

    function setTool(tool) {
        if (!root.tools[models[currentModelId]?.api_format] || !(tool in root.tools[models[currentModelId]?.api_format])) {
            root.addMessage(Translation.tr("Invalid tool. Supported tools:\n- %1").arg(root.availableTools.join("\n- ")), root.interfaceRole);
            return false;
        }
        Config.options.ai.tool = tool;
        return true;
    }
    
    function getTemperature() {
        return root.temperature;
    }

    function setTemperature(value) {
        if (value == NaN || value < 0 || value > 2) {
            root.addMessage(Translation.tr("Temperature must be between 0 and 2"), Ai.interfaceRole);
            return;
        }
        Persistent.states.ai.temperature = value;
        root.temperature = value;
        root.addMessage(Translation.tr("Temperature set to %1").arg(value), Ai.interfaceRole);
    }

    function setApiKey(key) {
        const model = models[currentModelId];
        if (!model.requires_key) {
            root.addMessage(Translation.tr("%1 does not require an API key").arg(model.name), Ai.interfaceRole);
            return;
        }
        if (!key || key.length === 0) {
            const model = models[currentModelId];
            root.addApiKeyAdvice(model)
            return;
        }
        KeyringStorage.setNestedField(["apiKeys", model.key_id], key.trim());
        root.addMessage(Translation.tr("API key set for %1").arg(model.name), Ai.interfaceRole);
    }

    function printApiKey() {
        const model = models[currentModelId];
        if (model.requires_key && model.auth_type !== "none") {
            const key = root.getCredential(model);
            if (key) {
                root.addMessage(Translation.tr("Credential (`%1`):\n\n```txt\n%2\n```").arg(model.auth_type).arg(key), Ai.interfaceRole);
            } else {
                root.addMessage(Translation.tr("No API key or OAuth2 token set for %1").arg(model.name), Ai.interfaceRole);
            }
        } else {
            root.addMessage(Translation.tr("%1 does not require authentication").arg(model.name), Ai.interfaceRole);
        }
    }

    Process {
        id: oauthProcess
        property string targetKeyId: ""
        property string targetModelName: ""
        property bool isRefresh: false
        property var pendingCallback: null
        stdout: SplitParser {
            onRead: line => {
                if (line.startsWith("AUTH_URL:")) {
                    const url = line.slice(9).trim();
                    if (!oauthProcess.isRefresh) {
                        root.addMessage(Translation.tr("Opening browser for **%1** OAuth2 sign-in...\n\nIf it didn't open, visit:\n%2").arg(oauthProcess.targetModelName).arg(url), Ai.interfaceRole);
                    }
                } else if (line.startsWith("DEVICE_CODE:")) {
                    const parts = line.slice(12).split("|");
                    const code = parts[0] ?? "";
                    const uri = parts[1] ?? "";
                    root.addMessage(Translation.tr("Enter code **`%1`** at %2 to sign in to **%3**...").arg(code).arg(uri).arg(oauthProcess.targetModelName), Ai.interfaceRole);
                } else if (line.startsWith("RESULT:")) {
                    try {
                        const res = JSON.parse(line.slice(7));
                        if (res.error) {
                            root.addMessage(Translation.tr("OAuth2 error for %1: %2").arg(oauthProcess.targetModelName).arg(res.error), Ai.interfaceRole);
                            oauthProcess.pendingCallback = null;
                            return;
                        }
                        KeyringStorage.setNestedField(["oauthTokens", oauthProcess.targetKeyId], res);
                        if (!oauthProcess.isRefresh) {
                            root.addMessage(Translation.tr("Signed in to **%1** via OAuth2!").arg(oauthProcess.targetModelName), Ai.interfaceRole);
                        }
                        const cb = oauthProcess.pendingCallback;
                        oauthProcess.pendingCallback = null;
                        if (cb) cb();
                    } catch (e) {
                        root.addMessage(Translation.tr("Failed to parse OAuth2 response: %1").arg(e), Ai.interfaceRole);
                    }
                }
            }
        }
    }

    function startOAuth2() {
        const model = models[currentModelId];
        if (!model || !model.oauth_config || (model.auth_type !== "oauth2_pkce" && model.auth_type !== "oauth2_device")) {
            root.addMessage(Translation.tr("%1 does not use OAuth2. Use `/key` to set an API key or token.").arg(model?.name ?? currentModelId), Ai.interfaceRole);
            return;
        }
        if (oauthProcess.running) {
            root.addMessage(Translation.tr("An OAuth2 login is already in progress."), Ai.interfaceRole);
            return;
        }
        const flow = model.auth_type === "oauth2_device" ? "device" : "pkce";
        oauthProcess.targetKeyId = model.key_id;
        oauthProcess.targetModelName = model.name;
        oauthProcess.isRefresh = false;
        oauthProcess.pendingCallback = null;
        oauthProcess.command = ["python3", root.oauthScriptPath, "--flow", flow, "--config", JSON.stringify(model.oauth_config)];
        oauthProcess.running = true;
    }

    function logoutAuth() {
        const model = models[currentModelId];
        if (!model || !model.requires_key || model.auth_type === "none") {
            root.addMessage(Translation.tr("%1 has no stored credentials.").arg(model?.name ?? currentModelId), Ai.interfaceRole);
            return;
        }
        KeyringStorage.setNestedField(["apiKeys", model.key_id], "");
        KeyringStorage.setNestedField(["oauthTokens", model.key_id], ({}));
        root.addMessage(Translation.tr("Signed out / cleared credentials for %1.").arg(model.name), Ai.interfaceRole);
    }

    function printTemperature() {
        root.addMessage(Translation.tr("Temperature: %1").arg(root.temperature), Ai.interfaceRole);
    }

    function clearMessages() {
        root.messageIDs = [];
        root.messageByID = ({});
        root.tokenCount.input = -1;
        root.tokenCount.output = -1;
        root.tokenCount.total = -1;
    }

    FileView {
        id: requesterScriptFile
    }

    Process {
        id: requester
        property list<string> baseCommand: ["bash"]
        property AiMessageData message
        property ApiStrategy currentStrategy

        function markDone() {
            requester.message.done = true;
            if (root.postResponseHook) {
                root.postResponseHook();
                root.postResponseHook = null; // Reset hook after use
            }
            root.saveChat("lastSession")
            root.responseFinished()
        }

        function makeRequest() {
            const model = models[currentModelId];

            // Fetch API keys / tokens if needed
            if (model?.requires_key && model?.auth_type !== "none" && !KeyringStorage.loaded) KeyringStorage.fetchKeyringData();

            // Auto-refresh OAuth2 token if expired or expiring within 60s
            const tokObj = root.oauthTokens?.[model?.key_id];
            const nowSec = Math.floor(Date.now() / 1000);
            if (model?.oauth_config && tokObj?.refresh_token && tokObj?.expires_at > 0 && tokObj.expires_at - nowSec < 60 && !oauthProcess.running) {
                oauthProcess.targetKeyId = model.key_id;
                oauthProcess.targetModelName = model.name;
                oauthProcess.isRefresh = true;
                oauthProcess.pendingCallback = () => requester.makeRequest();
                oauthProcess.command = ["python3", root.oauthScriptPath, "--flow", "refresh", "--config", JSON.stringify(model.oauth_config), "--refresh-token", tokObj.refresh_token];
                oauthProcess.running = true;
                return;
            }
            
            requester.currentStrategy = root.currentApiStrategy;
            requester.currentStrategy.reset(); // Reset strategy state

            /* Put API key / OAuth2 access token in environment variable */
            if (model.requires_key && model.auth_type !== "none") requester.environment[`${root.apiKeyEnvVarName}`] = root.getCredential(model)

            /* Build endpoint, request data */
            const endpoint = root.currentApiStrategy.buildEndpoint(model);
            const messageArray = root.messageIDs.map(id => root.messageByID[id]);
            const filteredMessageArray = messageArray.filter(message => message.role !== Ai.interfaceRole);
            const data = root.currentApiStrategy.buildRequestData(model, filteredMessageArray, root.systemPrompt, root.temperature, root.tools[model.api_format][root.currentTool], root.pendingFilePath);
            // console.log("[Ai] Request data: ", JSON.stringify(data, null, 2));

            let requestHeaders = {
                "Content-Type": "application/json",
            }
            if (model.extra_headers) {
                for (const [k, v] of Object.entries(model.extra_headers)) {
                    requestHeaders[k] = v;
                }
            }
            
            /* Create local message object */
            requester.message = root.aiMessageComponent.createObject(root, {
                "role": "assistant",
                "model": currentModelId,
                "content": "",
                "rawContent": "",
                "thinking": true,
                "done": false,
            });
            const id = idForMessage(requester.message);
            root.messageIDs = [...root.messageIDs, id];
            root.messageByID[id] = requester.message;

            /* Build header string for curl */ 
            let headerString = Object.entries(requestHeaders)
                .filter(([k, v]) => v && v.length > 0)
                .map(([k, v]) => `-H '${k}: ${v}'`)
                .join(' ');

            // console.log("Request headers: ", JSON.stringify(requestHeaders));
            // console.log("Header string: ", headerString);

            /* Get authorization header from model auth_type or strategy */
            let authHeader = "";
            if (model.requires_key && model.auth_type !== "none") {
                if (model.auth_type === "header" && model.auth_header) {
                    authHeader = `-H "${model.auth_header}: \$\{${root.apiKeyEnvVarName}\}"`;
                } else if (model.auth_type === "bearer") {
                    authHeader = `-H "Authorization: Bearer \$\{${root.apiKeyEnvVarName}\}"`;
                } else {
                    authHeader = requester.currentStrategy.buildAuthorizationHeader(root.apiKeyEnvVarName);
                }
            }
            
            /* Script shebang */
            const scriptShebang = "#!/usr/bin/env bash\n";

            /* Create extra setup when there's an attached file */
            let scriptFileSetupContent = ""
            if (root.pendingFilePath && root.pendingFilePath.length > 0) {
                requester.message.localFilePath = root.pendingFilePath;
                scriptFileSetupContent = requester.currentStrategy.buildScriptFileSetup(root.pendingFilePath);
                root.pendingFilePath = ""
            }

            /* Create command string */
            let scriptRequestContent = ""
            scriptRequestContent += `curl --no-buffer "${endpoint}"`
                + ` ${headerString}`
                + (authHeader ? ` ${authHeader}` : "")
                + ` --data '${CF.StringUtils.shellSingleQuoteEscape(JSON.stringify(data))}'`
                + "\n"
            
            /* Send the request */
            const scriptContent = requester.currentStrategy.finalizeScriptContent(scriptShebang + scriptFileSetupContent + scriptRequestContent)
            const shellScriptPath = CF.FileUtils.trimFileProtocol(root.requestScriptFilePath)
            requesterScriptFile.path = Qt.resolvedUrl(shellScriptPath)
            requesterScriptFile.setText(scriptContent)
            requester.command = baseCommand.concat([shellScriptPath]);
            requester.running = true
        }

        stdout: SplitParser {
            onRead: data => {
                if (data.length === 0) return;
                if (requester.message.thinking) requester.message.thinking = false;
                // console.log("[Ai] Raw response line: ", data);

                // Handle response line
                try {
                    const result = requester.currentStrategy.parseResponseLine(data, requester.message);
                    // console.log("[Ai] Parsed response result: ", JSON.stringify(result, null, 2));

                    if (result.functionCall) {
                        requester.message.functionCall = result.functionCall;
                        root.handleFunctionCall(result.functionCall.name, result.functionCall.args, requester.message);
                    }
                    if (result.tokenUsage) {
                        root.tokenCount.input = result.tokenUsage.input;
                        root.tokenCount.output = result.tokenUsage.output;
                        root.tokenCount.total = result.tokenUsage.total;
                    }
                    if (result.finished) {
                        requester.markDone();
                    }
                    
                } catch (e) {
                    console.log("[AI] Could not parse response: ", e);
                    requester.message.rawContent += data;
                    requester.message.content += data;
                }
            }
        }

        onExited: (exitCode, exitStatus) => {
            const result = requester.currentStrategy.onRequestFinished(requester.message);
            
            if (result.finished) {
                requester.markDone();
            } else if (!requester.message.done) {
                requester.markDone();
            }

            // Handle error responses
            if (requester.message.content.includes("API key not valid")) {
                root.addApiKeyAdvice(models[requester.message.model]);
            }
        }
    }

    function sendUserMessage(message) {
        if (message.length === 0) return;
        const attached = root.pendingFilePath;
        root.addMessage(message, "user", attached);
        requester.makeRequest();
    }

    function attachFile(filePath: string) {
        root.pendingFilePath = CF.FileUtils.trimFileProtocol(filePath);
    }

    function regenerate(messageIndex) {
        if (messageIndex < 0 || messageIndex >= messageIDs.length) return;
        const id = root.messageIDs[messageIndex];
        const message = root.messageByID[id];
        if (message.role !== "assistant") return;
        // Remove all messages after this one
        for (let i = root.messageIDs.length - 1; i >= messageIndex; i--) {
            root.removeMessage(i);
        }
        requester.makeRequest();
    }

    function createFunctionOutputMessage(name, output, includeOutputInChat = true) {
        return aiMessageComponent.createObject(root, {
            "role": "user",
            "content": `[[ Output of ${name} ]]${includeOutputInChat ? ("\n\n<think>\n" + output + "\n</think>") : ""}`,
            "rawContent": `[[ Output of ${name} ]]${includeOutputInChat ? ("\n\n<think>\n" + output + "\n</think>") : ""}`,
            "functionName": name,
            "functionResponse": output,
            "thinking": false,
            "done": true,
            // "visibleToUser": false,
        });
    }

    function addFunctionOutputMessage(name, output) {
        const aiMessage = createFunctionOutputMessage(name, output);
        const id = idForMessage(aiMessage);
        root.messageIDs = [...root.messageIDs, id];
        root.messageByID[id] = aiMessage;
    }

    function rejectCommand(message: AiMessageData) {
        if (!message.functionPending) return;
        message.functionPending = false; // User decided, no more "thinking"
        addFunctionOutputMessage(message.functionName, Translation.tr("Command rejected by user"))
    }

    function approveCommand(message: AiMessageData) {
        if (!message.functionPending) return;
        message.functionPending = false; // User decided, no more "thinking"

        const responseMessage = createFunctionOutputMessage(message.functionName, "", false);
        const id = idForMessage(responseMessage);
        root.messageIDs = [...root.messageIDs, id];
        root.messageByID[id] = responseMessage;

        commandExecutionProc.message = responseMessage;
        commandExecutionProc.baseMessageContent = responseMessage.content;
        commandExecutionProc.shellCommand = message.functionCall.args.command;
        commandExecutionProc.running = true; // Start the command execution
    }

    Process {
        id: commandExecutionProc
        property string shellCommand: ""
        property AiMessageData message
        property string baseMessageContent: ""
        command: ["bash", "-c", shellCommand]
        stdout: SplitParser {
            onRead: (output) => {
                commandExecutionProc.message.functionResponse += output + "\n\n";
                const updatedContent = commandExecutionProc.baseMessageContent + `\n\n<think>\n<tt>${commandExecutionProc.message.functionResponse}</tt>\n</think>`;
                commandExecutionProc.message.rawContent = updatedContent;
                commandExecutionProc.message.content = updatedContent;
            }
        }
        onExited: (exitCode, exitStatus) => {
            commandExecutionProc.message.functionResponse += `[[ Command exited with code ${exitCode} (${exitStatus}) ]]\n`;
            requester.makeRequest(); // Continue
        }
    }

    function handleFunctionCall(name, args: var, message: AiMessageData) {
        if (name === "switch_to_search_mode") {
            const modelId = root.currentModelId;
            root.currentTool = "search"
            root.postResponseHook = () => { root.currentTool = "functions" }
            addFunctionOutputMessage(name, Translation.tr("Switched to search mode. Continue with the user's request."))
            requester.makeRequest();
        } else if (name === "get_shell_config") {
            const configJson = CF.ObjectUtils.toPlainObject(Config.options)
            addFunctionOutputMessage(name, JSON.stringify(configJson));
            requester.makeRequest();
        } else if (name === "set_shell_config") {
            if (!args.key || !args.value) {
                addFunctionOutputMessage(name, Translation.tr("Invalid arguments. Must provide `key` and `value`."));
                return;
            }
            const key = args.key;
            const value = args.value;
            Config.setNestedValue(key, value);
        } else if (name === "run_shell_command") {
            if (!args.command || args.command.length === 0) {
                addFunctionOutputMessage(name, Translation.tr("Invalid arguments. Must provide `command`."));
                return;
            }
            const contentToAppend = `\n\n**Command execution request**\n\n\`\`\`command\n${args.command}\n\`\`\``;
            message.rawContent += contentToAppend;
            message.content += contentToAppend;
            message.functionPending = true; // Use thinking to indicate the command is waiting for approval
        }
        else root.addMessage(Translation.tr("Unknown function call: %1").arg(name), "assistant");
    }

    function chatToJson() {
        return root.messageIDs.map(id => {
            const message = root.messageByID[id]
            return ({
                "role": message.role,
                "rawContent": message.rawContent,
                "fileMimeType": message.fileMimeType,
                "fileUri": message.fileUri,
                "localFilePath": message.localFilePath,
                "model": message.model,
                "thinking": false,
                "done": true,
                "annotations": message.annotations,
                "annotationSources": message.annotationSources,
                "functionName": message.functionName,
                "functionCall": message.functionCall,
                "functionResponse": message.functionResponse,
                "visibleToUser": message.visibleToUser,
            })
        })
    }

    FileView {
        id: chatSaveFile
        property string chatName: ""
        path: chatName.length > 0 ? `${Directories.aiChats}/${chatName}.json` : ""
        blockLoading: true // Prevent race conditions
    }

    /**
     * Saves chat to a JSON list of message objects.
     * @param chatName name of the chat
     */
    function saveChat(chatName) {
        chatSaveFile.chatName = chatName.trim()
        const saveContent = JSON.stringify(root.chatToJson())
        chatSaveFile.setText(saveContent)
        getSavedChats.running = true;
    }

    /**
     * Loads chat from a JSON list of message objects.
     * @param chatName name of the chat
     */
    function loadChat(chatName) {
        try {
            chatSaveFile.chatName = chatName.trim()
            chatSaveFile.reload()
            const saveContent = chatSaveFile.text()
            // console.log(saveContent)
            const saveData = JSON.parse(saveContent)
            root.clearMessages()
            root.messageIDs = saveData.map((_, i) => {
                return i
            })
            // console.log(JSON.stringify(messageIDs))
            for (let i = 0; i < saveData.length; i++) {
                const message = saveData[i];
                root.messageByID[i] = root.aiMessageComponent.createObject(root, {
                    "role": message.role,
                    "rawContent": message.rawContent,
                    "content": message.rawContent,
                    "fileMimeType": message.fileMimeType,
                    "fileUri": message.fileUri,
                    "localFilePath": message.localFilePath,
                    "model": message.model,
                    "thinking": message.thinking,
                    "done": message.done,
                    "annotations": message.annotations,
                    "annotationSources": message.annotationSources,
                    "functionName": message.functionName,
                    "functionCall": message.functionCall,
                    "functionResponse": message.functionResponse,
                    "visibleToUser": message.visibleToUser,
                });
            }
        } catch (e) {
            console.log("[AI] Could not load chat: ", e);
        } finally {
            getSavedChats.running = true;
        }
    }
}
