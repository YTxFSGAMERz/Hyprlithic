import QtQuick
import qs.modules.common
import qs.modules.common.functions as CF

ApiStrategy {
    property bool isReasoning: false

    function buildEndpoint(model: AiModel): string {
        return model.endpoint;
    }

    function buildRequestData(model: AiModel, messages, systemPrompt: string, temperature: real, tools: list<var>, filePath: string) {
        let formattedMessages = [];
        for (let i = 0; i < messages.length; i++) {
            const msg = messages[i];
            if (msg.role !== "user" && msg.role !== "assistant") continue;
            formattedMessages.push({
                "role": msg.role,
                "content": msg.rawContent ?? ""
            });
        }

        let baseData = {
            "model": model.model,
            "max_tokens": 8192,
            "stream": true,
            "messages": formattedMessages,
            "temperature": temperature
        };
        if (systemPrompt && systemPrompt.length > 0) {
            baseData["system"] = systemPrompt;
        }
        if (tools && tools.length > 0) {
            baseData["tools"] = tools;
        }
        return model.extraParams ? Object.assign({}, baseData, model.extraParams) : baseData;
    }

    function buildAuthorizationHeader(apiKeyEnvVarName: string): string {
        return `-H "x-api-key: \$\{${apiKeyEnvVarName}\}" -H "anthropic-version: 2023-06-01"`;
    }

    function parseResponseLine(line: string, message: AiMessageData) {
        let cleanData = line.trim();
        if (cleanData.length === 0) return;
        if (cleanData.startsWith("event:")) return;
        if (cleanData.startsWith("data:")) {
            cleanData = cleanData.slice(5).trim();
        }
        if (cleanData === "[DONE]" || cleanData.length === 0) return;

        try {
            const dataJson = JSON.parse(cleanData);
            let newContent = "";

            if (dataJson.type === "content_block_delta" && dataJson.delta) {
                if (dataJson.delta.type === "text_delta" && dataJson.delta.text) {
                    if (isReasoning) {
                        isReasoning = false;
                        const endBlock = "\n\n</think>\n\n";
                        message.content += endBlock;
                        message.rawContent += endBlock;
                    }
                    newContent = dataJson.delta.text;
                } else if (dataJson.delta.type === "thinking_delta" && dataJson.delta.thinking) {
                    if (!isReasoning) {
                        isReasoning = true;
                        const startBlock = "\n\n<think>\n\n";
                        message.content += startBlock;
                        message.rawContent += startBlock;
                    }
                    newContent = dataJson.delta.thinking;
                }
            } else if (dataJson.type === "message_start" && dataJson.message?.usage) {
                message.tokenCount.input = dataJson.message.usage.input_tokens ?? -1;
            } else if (dataJson.type === "message_delta" && dataJson.usage) {
                message.tokenCount.output = dataJson.usage.output_tokens ?? -1;
                if (message.tokenCount.input >= 0 && message.tokenCount.output >= 0) {
                    message.tokenCount.total = message.tokenCount.input + message.tokenCount.output;
                }
            } else if (dataJson.type === "error" && dataJson.error) {
                newContent = `\n\nError: ${dataJson.error.message ?? JSON.stringify(dataJson.error)}`;
            }

            if (newContent.length > 0) {
                message.content += newContent;
                message.rawContent += newContent;
            }
        } catch (e) {
            // Ignore partial/non-JSON lines
        }
    }

    function onRequestFinished(message: AiMessageData): var {
        if (isReasoning) {
            isReasoning = false;
            const endBlock = "\n\n</think>\n\n";
            message.content += endBlock;
            message.rawContent += endBlock;
        }
        return {};
    }

    function reset() {
        isReasoning = false;
    }
}
