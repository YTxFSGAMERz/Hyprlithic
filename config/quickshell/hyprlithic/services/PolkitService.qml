pragma Singleton
pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Services.Polkit

Singleton {
    id: root
    readonly property bool isAgentOwner: Quickshell.env("QS_ENABLE_POLKIT") !== "0"
    property var agent: null
    readonly property bool active: root.agent?.isActive ?? false
    readonly property var flow: root.agent?.flow ?? null
    property bool interactionAvailable: false
    property string cleanMessage: {
        if (!root.flow) return "";
        return root.flow.message.endsWith(".")
            ? root.flow.message.slice(0, -1)
            : root.flow.message
    }
    property string cleanPrompt: {
        const inputPrompt = PolkitService.flow?.inputPrompt.trim() ?? "";
        const cleanedInputPrompt = inputPrompt.endsWith(":") ? inputPrompt.slice(0, -1) : inputPrompt;
        const usePasswordChars = !PolkitService.flow?.responseVisible ?? true
        return cleanedInputPrompt || (usePasswordChars ? Translation.tr("Password") : Translation.tr("Input"))
    }

    function cancel() {
        root.flow?.cancelAuthenticationRequest()
    }

    function submit(string) {
        root.flow?.submit(string)
        root.interactionAvailable = false
    }

    Connections {
        target: root.flow
        function onAuthenticationFailed() {
            root.interactionAvailable = true;
        }
    }

    Component {
        id: polkitAgentComponent
        PolkitAgent {
            onAuthenticationRequestStarted: {
                root.interactionAvailable = true;
            }
        }
    }

    Component.onCompleted: {
        if (root.isAgentOwner) {
            root.agent = polkitAgentComponent.createObject(root);
        }
    }
}
