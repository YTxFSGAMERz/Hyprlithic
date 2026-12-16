import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Qt5Compat.GraphicalEffects
import qs
import qs.services
import qs.modules.common
import qs.modules.ii.settings.pages
import qs.modules.common.widgets
import qs.modules.common.functions as CF

Item {
    id: root
    property real contentPadding: 8
    property int currentPage: 0
    property bool showingProfile: false
    property bool isMinimal: Config.options.settings.style === "minimal"
    property string searchQuery: ""

    function focusSearch() {
        searchInput.forceActiveFocus();
        searchInput.selectAll();
    }

    function handleEscape() {
        if (searchInput.text !== "") {
            searchInput.text = "";
            return true;
        }
        return false;
    }

    function backupConfig() {
        const cfgDir = CF.FileUtils.trimFileProtocol(Directories.config) + "/hyprlithic";
        const cmd = `ts=$(date +%Y%m%d-%H%M%S) && dst="${cfgDir}/config.backup-$ts.json" && cp "${cfgDir}/config.json" "$dst" && notify-send "Hyprlithic Settings" "Config backed up to $(basename "$dst")" -a "Hyprlithic" -i "document-save"`;
        Quickshell.execDetached(["bash", "-c", cmd]);
    }

    function restartShell() {
        Quickshell.execDetached(["bash", "-c", "systemctl --user restart hyprlithic-shell.service || (pkill -x qs; nohup qs -p ~/.config/quickshell/hyprlithic >/dev/null 2>&1 &)"]);
    }

    function goToTarget(target) {
        const idx = root.pages.findIndex(p => p.id === target.page);
        if (idx < 0) return;
        root.currentPage = idx;
        root.showingProfile = false;
        if (!target.label) return;

        const loader = pagesRepeater.itemAt(idx);
        if (!loader) return;
        const run = () => loader.item?.goTo(target.label, target.section, target.subsection);
        if (loader.item) {
            run();
        } else {
            const onceLoaded = () => {
                loader.loaded.disconnect(onceLoaded);
                run();
            };
            loader.loaded.connect(onceLoaded);
        }
    }

    Connections {
        target: GlobalStates
        function onSettingsTargetChanged() {
            const target = GlobalStates.settingsTarget;
            if (!target) return;
            root.goToTarget(target);
            GlobalStates.settingsTarget = null;
        }
    }

    onCurrentPageChanged: {
        if (root.pages[currentPage]?.id === "about") {
            if (SystemInfo.cpu === "") SystemInfo.refresh()
            Updates.refresh()
        }
    }
    
    property var pages: SettingsPages.pages

    Component.onCompleted: {
        Config.readWriteDelay = GlobalStates.settingsOpen ? 0 : 50;
    }

    Connections {
        target: GlobalStates
        function onSettingsOpenChanged() {
            Config.readWriteDelay = GlobalStates.settingsOpen ? 0 : 50;
            if (!GlobalStates.settingsOpen) searchInput.text = "";
        }
    }

    ColumnLayout {
        anchors {
            fill: parent
            margins: contentPadding
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: contentPadding

            Rectangle {
                id: navRailWrapper
                Layout.fillHeight: true
                Layout.margins: 0
                implicitWidth: navRail.expanded ? 195 : fab.baseSize
                color: isMinimal ? "transparent" : Appearance.colors.colLayer1
                radius: Appearance.rounding.normal

                Behavior on implicitWidth {
                    animation: Appearance.animation.elementMoveFast.numberAnimation.createObject(this)
                }

                NavigationRail {
                    id: navRail
                    anchors { left: parent.left; top: parent.top; bottom: parent.bottom; leftMargin: 20 }
                    spacing: 10
                    expanded: root.width > 900

                    Item {
                        id: profileRowContainer
                        visible: true
                        Layout.fillWidth: false
                        Layout.margins: isMinimal ? 0 : 5
                        Layout.topMargin: 15
                        Layout.bottomMargin: isMinimal ? -30 : 0
                        implicitHeight: profileRow.implicitHeight
                        implicitWidth: profileRow.implicitWidth

                        RowLayout {
                            id: profileRow
                            anchors.fill: parent
                            spacing: 10

                            UserAvatar {
                                width: 48
                                height: 48
                            }

                            ColumnLayout {
                                spacing: 2
                                Layout.fillWidth: true
                                visible: !isMinimal

                                StyledText {
                                    text: Config.options.profile.displayName === "" ? SystemInfo.username : Config.options.profile.displayName
                                    font.pixelSize: Appearance.font.pixelSize.normal
                                    color: Appearance.colors.colOnLayer1
                                    font.weight: Font.Medium
                                    elide: Text.ElideRight
                                    Layout.maximumWidth: 100
                                }

                                StyledText {
                                    id: distroText
                                    font.pixelSize: Appearance.font.pixelSize.smaller
                                    color: Appearance.colors.colSubtext
                                    elide: Text.ElideRight
                                    Layout.maximumWidth: 100

                                    text: {
                                        const d = Config.options.profile.descriptionText
                                        if (d === "::uptime::") return Translation.tr("Up • %1").arg(DateTime.uptime)
                                        return SystemInfo.distroName
                                    }
                                }
                            }
                        }

                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: root.showingProfile = !root.showingProfile
                        }
                    }

                    Rectangle {
                        Layout.preferredWidth: isMinimal ? 50 : 160
                        Layout.topMargin: isMinimal ? 30 : -5
                        Layout.bottomMargin: isMinimal ? -30 : 0
                        height: 2
                        gradient: Gradient {
                            orientation: Gradient.Horizontal
                            GradientStop { position: 0.0; color: "transparent" }
                            GradientStop { position: 0.2; color: Appearance.colors.colOutline }
                            GradientStop { position: 0.8; color: Appearance.colors.colOutline }
                            GradientStop { position: 1.0; color: "transparent" }
                        }
                        opacity: 0.15
                    }

                    FloatingActionButton {
                        id: fab
                        visible: !isMinimal
                        Layout.bottomMargin: -25
                        property bool justCopied: false
                        iconText: justCopied ? "check" : "edit"
                        buttonText: justCopied ? Translation.tr("Path copied") : Translation.tr("Config file")
                        expanded: navRail.expanded
                        downAction: () => {
                            Qt.openUrlExternally(`${Directories.config}/hyprlithic/config.json`);
                        }
                        altAction: () => {
                            Quickshell.clipboardText = CF.FileUtils.trimFileProtocol(`${Directories.config}/hyprlithic/config.json`);
                            fab.justCopied = true;
                            revertTextTimer.restart()
                        }
                        Timer {
                            id: revertTextTimer
                            interval: 1500
                            onTriggered: fab.justCopied = false
                        }
                        StyledToolTip {
                            text: Translation.tr("Open the shell config file\nAlternatively right-click to copy path")
                        }
                    }

                    NavigationRailTabArray {
                        currentIndex: root.currentPage
                        expanded: navRail.expanded
                        colToggled: root.showingProfile ? "transparent" : Appearance.colors.colSecondaryContainer
                        Repeater {
                            model: root.pages
                            NavigationRailButton {
                                required property var index
                                required property var modelData
                                toggled: root.currentPage === index && !root.showingProfile
                                onPressed: {
                                    root.currentPage = index
                                    root.showingProfile = false
                                }
                                expanded: navRail.expanded
                                buttonIcon: modelData.icon
                                buttonIconRotation: modelData.iconRotation || 0
                                buttonText: modelData.name
                                showToggledHighlight: false
                            }
                        }
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 6

                RowLayout {
                    id: topSearchBar
                    Layout.fillWidth: true
                    Layout.topMargin: 6
                    Layout.leftMargin: 12
                    Layout.rightMargin: 12
                    spacing: 8
                    z: 20

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 38
                        radius: Appearance.rounding.full
                        color: Appearance.colors.colLayer1
                        border.width: searchInput.activeFocus ? 2 : 1
                        border.color: searchInput.activeFocus
                            ? Appearance.colors.colPrimary
                            : CF.ColorUtils.transparentize(Appearance.colors.colOutlineVariant, 0.5)

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 8
                            spacing: 8

                            MaterialSymbol {
                                text: "search"
                                iconSize: 18
                                color: searchInput.activeFocus ? Appearance.colors.colPrimary : Appearance.colors.colSubtext
                            }

                            TextInput {
                                id: searchInput
                                Layout.fillWidth: true
                                Layout.alignment: Qt.AlignVCenter
                                color: Appearance.colors.colOnLayer1
                                selectionColor: Appearance.colors.colSecondaryContainer
                                selectedTextColor: Appearance.colors.colOnSecondaryContainer
                                font.family: Appearance.font.family.main
                                font.pixelSize: Appearance.font.pixelSize.small
                                clip: true
                                onTextChanged: root.searchQuery = text

                                Text {
                                    anchors.fill: parent
                                    verticalAlignment: Text.AlignVCenter
                                    text: Translation.tr("Search settings... (Ctrl+F)")
                                    color: Appearance.colors.colSubtext
                                    font: parent.font
                                    visible: !parent.text && !parent.activeFocus
                                    elide: Text.ElideRight
                                }
                            }

                            RippleButton {
                                visible: searchInput.text !== ""
                                implicitWidth: 26
                                implicitHeight: 26
                                buttonRadius: 13
                                colBackground: "transparent"
                                onClicked: searchInput.text = ""
                                contentItem: Item {
                                    MaterialSymbol {
                                        anchors.centerIn: parent
                                        text: "close"
                                        iconSize: 16
                                        color: Appearance.colors.colSubtext
                                    }
                                }
                            }
                        }
                    }

                    RippleButtonWithIcon {
                        implicitHeight: 38
                        buttonRadius: Appearance.rounding.full
                        materialIcon: "save"
                        mainText: isMinimal ? "" : Translation.tr("Backup")
                        colBackground: Appearance.colors.colLayer1
                        onClicked: root.backupConfig()
                        StyledToolTip { text: Translation.tr("Backup config.json to ~/.config/hyprlithic/") }
                    }

                    RippleButtonWithIcon {
                        implicitHeight: 38
                        buttonRadius: Appearance.rounding.full
                        materialIcon: "restart_alt"
                        mainText: isMinimal ? "" : Translation.tr("Reload")
                        colBackground: Appearance.colors.colLayer1
                        onClicked: root.restartShell()
                        StyledToolTip { text: Translation.tr("Restart Hyprlithic Shell") }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    color: "transparent"
                    radius: Appearance.rounding.screenRounding - Appearance.sizes.hyprlandGapsOut

                    Item {
                        anchors.fill: parent

                        Repeater {
                            id: pagesRepeater
                            model: root.pages
                            Loader {
                                id: pageLoader
                                required property var modelData
                                required property var index
                                source: modelData.component

                                active: Config.ready && GlobalStates.settingsOpen && (root.currentPage === index || item !== null)

                                anchors.fill: parent

                                property bool isActive: root.currentPage === index && !root.showingProfile
                                opacity: isActive ? 1 : 0
                                enabled: isActive
                                visible: isActive
                                anchors.topMargin: isActive ? 0 : 12

                                onLoaded: {
                                    if (root.currentPage === index && !root.showingProfile) {
                                        GlobalStates.currentPageInstance = item;
                                    }
                                }

                                onIsActiveChanged: {
                                    if (isActive && item) {
                                        GlobalStates.currentPageInstance = item;
                                    } else if (!isActive && GlobalStates.currentPageInstance === item) {
                                        GlobalStates.currentPageInstance = null;
                                    }
                                }

                                Behavior on opacity {
                                    NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
                                }
                                Behavior on anchors.topMargin {
                                    NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
                                }
                            }
                        }

                        Loader {
                            id: profileLoader
                            active: Config.ready && GlobalStates.settingsOpen && (root.showingProfile || item !== null)
                            anchors.fill: parent
                            source: Qt.resolvedUrl("pages/Profile.qml")

                            property bool isActive: root.showingProfile
                            opacity: isActive ? 1 : 0
                            enabled: isActive
                            visible: isActive
                            anchors.topMargin: isActive ? 0 : 12

                            onIsActiveChanged: {
                                if (isActive && item) {
                                    GlobalStates.currentPageInstance = item;
                                } else if (!isActive && GlobalStates.currentPageInstance === item) {
                                    GlobalStates.currentPageInstance = null;
                                }
                            }

                            Behavior on opacity {
                                NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
                            }
                            Behavior on anchors.topMargin {
                                NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
                            }
                        }

                        // In-window search results overlay
                        Rectangle {
                            id: searchResultsPopup
                            readonly property var matches: root.searchQuery.trim() === ""
                                ? []
                                : SettingsSearchIndex.search(root.searchQuery, 15)
                            visible: root.searchQuery.trim() !== ""
                            z: 30
                            anchors {
                                top: parent.top
                                left: parent.left
                                right: parent.right
                                margins: 12
                            }
                            implicitHeight: matches.length === 0 ? 64 : Math.min(340, matches.length * 46 + 16)
                            radius: Appearance.rounding.normal
                            color: Appearance.colors.colLayer1
                            border.width: 1
                            border.color: CF.ColorUtils.transparentize(Appearance.colors.colOutlineVariant, 0.4)

                            StyledText {
                                anchors.centerIn: parent
                                visible: searchResultsPopup.matches.length === 0
                                text: Translation.tr("No matching settings found")
                                color: Appearance.colors.colSubtext
                            }

                            ListView {
                                anchors.fill: parent
                                anchors.margins: 8
                                spacing: 4
                                clip: true
                                visible: searchResultsPopup.matches.length > 0
                                model: searchResultsPopup.matches

                                delegate: RippleButton {
                                    required property var modelData
                                    width: ListView.view.width
                                    implicitHeight: 42
                                    buttonRadius: Appearance.rounding.small
                                    colBackground: "transparent"
                                    colBackgroundHover: Appearance.colors.colLayer2
                                    onClicked: {
                                        root.goToTarget({
                                            page: modelData.pageId,
                                            label: modelData.kind === "page" ? "" : modelData.label,
                                            section: modelData.section ?? "",
                                            subsection: modelData.subsection ?? ""
                                        });
                                        searchInput.text = "";
                                    }

                                    contentItem: RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 10
                                        anchors.rightMargin: 10
                                        spacing: 10

                                        MaterialSymbol {
                                            text: modelData.icon ?? "settings"
                                            iconSize: 18
                                            color: Appearance.colors.colPrimary
                                        }

                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: 0
                                            StyledText {
                                                Layout.fillWidth: true
                                                text: modelData.label ?? ""
                                                color: Appearance.colors.colOnLayer1
                                                font.pixelSize: Appearance.font.pixelSize.small
                                                font.weight: Font.Medium
                                                elide: Text.ElideRight
                                            }
                                            StyledText {
                                                Layout.fillWidth: true
                                                text: [modelData.pageName, modelData.section, modelData.subsection].filter(Boolean).join(" › ")
                                                color: Appearance.colors.colSubtext
                                                font.pixelSize: Appearance.font.pixelSize.smaller
                                                elide: Text.ElideRight
                                            }
                                        }

                                        MaterialSymbol {
                                            text: "arrow_forward"
                                            iconSize: 16
                                            color: Appearance.colors.colSubtext
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}