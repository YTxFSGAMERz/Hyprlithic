import QtQuick;

/**
 * An AI model representation.
 * - name: Friendly name of the model
 * - icon: Icon name of the model
 * - description: Description of the model
 * - endpoint: Endpoint of the model
 * - model: Model code (like gpt-4.1 or gemini-2.5-flash)
 * - requires_key: Whether the model requires authentication
 * - key_id: The identifier of the API key / OAuth token. Use the same identifier for models sharing credentials.
 * - key_get_link: Link to get an API key
 * - key_get_description: Description of pricing and how to get an API key
 * - api_format: "openai" | "gemini" | "mistral" | "anthropic"
 * - auth_type: "api_key" | "bearer" | "header" | "oauth2_pkce" | "oauth2_device" | "none"
 * - auth_header: Custom header name when auth_type is "header"
 * - extra_headers: Extra static HTTP headers object
 * - oauth_config: OAuth2 configuration object (auth_url, token_url, device_code_url, exchange_url, client_id, scopes)
 * - extraParams: Extra parameters to be passed to the model. This is a JSON object.
 */

QtObject {
    property string name
    property string icon
    property string description
    property string homepage
    property string endpoint
    property string model
    property bool requires_key: true
    property string key_id
    property string key_get_link
    property string key_get_description
    property string api_format: "openai"
    property string auth_type: requires_key ? "api_key" : "none"
    property string auth_header: ""
    property var extra_headers: ({})
    property var oauth_config: null
    property var tools
    property var extraParams: ({})
}
