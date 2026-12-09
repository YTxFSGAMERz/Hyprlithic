import qs.modules.common
import qs.modules.common.models
import qs.modules.common.functions
import QtQuick
import Qt.labs.folderlistmodel
import Quickshell
import Quickshell.Io
pragma Singleton
pragma ComponentBehavior: Bound

/**
 * Provides a list of wallpapers and an "apply" action that calls the existing
 * switchwall.sh script. Pretty much a limited file browsing service.
 */
Singleton {
    id: root

    property string thumbgenScriptPath: `${FileUtils.trimFileProtocol(Directories.scriptPath)}/thumbnails/thumbgen-venv.sh`
    property string generateThumbnailsMagickScriptPath: `${FileUtils.trimFileProtocol(Directories.scriptPath)}/thumbnails/generate-thumbnails-magick.sh`
    property string luminanceScriptPath: `${FileUtils.trimFileProtocol(Directories.scriptPath)}/colors/wallpaper_luminance.py`
    property var luminanceMap: ({})
    readonly property string themeMode: Config.options?.appearance?.themeMode ?? ((Config.options?.appearance?.smartTheme ?? false) ? "smart" : (Appearance.m3colors.darkmode ? "dark" : "light"))
    readonly property bool isLightGlass: (Config.options?.background?.widgets?.glass?.enable ?? false) && themeMode === "smart" && luminanceMap[FileUtils.trimFileProtocol(confirmedPath || Config.options?.background?.wallpaperPath || "")] === "light"
    onThemeModeChanged: debounceFilterTimer.restart()
    function getCleanDirPath(path) {
        if (!path) return "";
        return FileUtils.trimFileProtocol(path.toString()).replace(/\/+$/, "");
    }

    property alias directory: folderModel.folder
    readonly property string effectiveDirectory: getCleanDirPath(folderModel.folder)
    property url defaultFolder: Qt.resolvedUrl(`${Directories.pictures}/Wallpapers`)
    property alias folderModel: folderModel // Expose for direct binding when needed
    property alias wallpaperModel: wallpaperModel
    property string sortMode: Config.options.wallpaperSelector?.sortMode || "custom"
    onSortModeChanged: debounceFilterTimer.restart()
    property var orderMap: ({})
    property bool orderLoaded: false
    property string searchQuery: ""
    readonly property list<string> extensions: [ // TODO: add videos
        "jpg", "jpeg", "png", "webp", "avif", "bmp", "svg"
    ]
    property list<string> wallpapers: [] // List of absolute file paths (without file://)
    readonly property bool thumbnailGenerationRunning: thumbgenProc.running
    property real thumbnailGenerationProgress: 0
    property string previewPath: ""  // Set during arrow navigation; empty by default
    property string confirmedPath: ""  // Holds confirmed path until config catches up

    Connections {
        target: Config.options.background
        function onWallpaperPathChanged() {
            root.confirmedPath = "";
        }
    }

    signal changed()
    signal thumbnailGenerated(directory: string)
    signal thumbnailGeneratedFile(filePath: string)

    function load () {} // For forcing initialization

    function startPreview(path) {
        if (!path || path.length === 0) return;
        root.previewPath = path;
    }

    function stopPreview() {
        root.previewPath = "";
    }

    // Executions
    Process {
        id: applyProc
    }
    
    function openFallbackPicker(darkMode = Appearance.m3colors.darkmode, startDir = "") {
        const mode = root.themeMode === "smart" ? "auto" : (darkMode ? "dark" : "light");
        const args = [Directories.wallpaperSwitchScriptPath, "--mode", mode];
        if (startDir !== "") {
            args.push("--start-dir", startDir);
        }
        Quickshell.execDetached(args);
    }

    function apply(path, darkMode = Appearance.m3colors.darkmode) {
        if (!path || path.length === 0) return;
        root.confirmedPath = path;
        root.previewPath = "";
        const mode = root.themeMode === "smart" ? "auto" : root.themeMode;
        Quickshell.execDetached([Directories.wallpaperSwitchScriptPath, "--mode", mode, "--image", path]);
        root.changed()
    }

    function setThemeMode(mode) {
        if (!["smart", "light", "dark"].includes(mode)) return;
        if (Config.options?.appearance) {
            Config.options.appearance.themeMode = mode;
            Config.options.appearance.smartTheme = (mode === "smart");
        }
        Config.setNestedValue("appearance.themeMode", mode);
        Config.setNestedValue("appearance.smartTheme", mode === "smart");
        root.applyFilter();

        const cur = FileUtils.trimFileProtocol(root.confirmedPath || Config.options.background.wallpaperPath || "");
        if (mode === "smart") {
            const args = [Directories.wallpaperSwitchScriptPath, "--mode", "auto", "--noswitch"];
            if (cur.length > 0) args.push("--image", cur);
            Quickshell.execDetached(args);
            return;
        }
        const curLum = root.luminanceMap[cur];
        if (curLum && curLum !== mode) {
            const replacement = root.getRandomWallpaperPath(cur);
            if (replacement && replacement.length > 0) {
                root.apply(replacement, mode === "dark");
                return;
            }
        }
        Quickshell.execDetached([Directories.wallpaperSwitchScriptPath, "--mode", mode, "--noswitch"]);
    }

    function cycleThemeMode() {
        const order = ["smart", "light", "dark"];
        const idx = order.indexOf(root.themeMode);
        const next = order[(idx + 1) % order.length];
        root.setThemeMode(next);
    }

    Process {
        id: selectProc
        property string filePath: ""
        property bool darkMode: Appearance.m3colors.darkmode
        property var onFileSelected: null
        function select(filePath, darkMode = Appearance.m3colors.darkmode, onFileSelected = null) {
            selectProc.filePath = filePath
            selectProc.darkMode = darkMode
            selectProc.onFileSelected = onFileSelected
            selectProc.exec(["test", "-d", FileUtils.trimFileProtocol(filePath)])
        }
        onExited: (exitCode, exitStatus) => {
            if (exitCode === 0) {
                setDirectory(selectProc.filePath);
                return;
            }
            if (selectProc.onFileSelected) {
                selectProc.onFileSelected(selectProc.filePath);
            } else {
                root.apply(selectProc.filePath, selectProc.darkMode);
            }
        }
    }

    function select(filePath, darkMode = Appearance.m3colors.darkmode, onFileSelected = null) {
        selectProc.select(filePath, darkMode, onFileSelected);
    }

    function randomFromCurrentFolder(darkMode = Appearance.m3colors.darkmode) {
        const filePath = root.getRandomWallpaperPath("");
        print("Randomly selected wallpaper:", filePath);
        if (filePath) root.select(filePath, root.themeMode === "dark" || (root.themeMode === "smart" && darkMode));
    }

    function getRandomWallpaperPath(excludePath = "") {
        const count = wallpaperModel.count > 0 ? wallpaperModel.count : folderModel.count;
        if (count === 0) return "";
        const excludeClean = FileUtils.trimFileProtocol(excludePath);
        const candidates = [];
        for (let i = 0; i < count; i++) {
            const item = wallpaperModel.count > 0 ? wallpaperModel.get(i) : null;
            if (item && item.fileIsDir) continue;
            if (!item && folderModel.get(i, "fileIsDir")) continue;
            const path = item ? item.filePath : (folderModel.get(i, "filePath") || FileUtils.trimFileProtocol(folderModel.get(i, "fileURL")));
            if (path && path.length && FileUtils.trimFileProtocol(path) !== excludeClean) {
                candidates.push(path);
            }
        }
        if (candidates.length === 0) return "";
        return candidates[Math.floor(Math.random() * candidates.length)];
    }

    Process {
        id: validateDirProc
        property string nicePath: ""
        property bool createIfMissing: false
        function setDirectoryIfValid(path, createIfMissing = false) {
            validateDirProc.nicePath = FileUtils.trimFileProtocol(path).replace(/\/+$/, "")
            if (/^\/*$/.test(validateDirProc.nicePath)) validateDirProc.nicePath = "/";
            validateDirProc.createIfMissing = createIfMissing;
            validateDirProc.exec([
                "bash", "-c",
                'if [ -d "$1" ]; then echo dir; elif [ -f "$1" ]; then echo file; elif [ "$2" = "1" ]; then mkdir -p "$1" && echo dir || echo invalid; else echo invalid; fi',
                "--",
                validateDirProc.nicePath,
                createIfMissing ? "1" : "0"
            ])
        }
        stdout: StdioCollector {
            onStreamFinished: {
                const result = text.trim()
                if (result === "dir") {
                    root.directory = Qt.resolvedUrl(validateDirProc.nicePath)
                } else if (result === "file") {
                    root.directory = Qt.resolvedUrl(FileUtils.parentDirectory(validateDirProc.nicePath))
                } else {
                    // Ignore invalid path
                }
            }
        }
    }
    function setDirectory(path, createIfMissing = false) {
        validateDirProc.setDirectoryIfValid(path, createIfMissing)
    }
    function navigateUp() {
        folderModel.navigateUp()
    }
    function navigateBack() {
        folderModel.navigateBack()
    }
    function navigateForward() {
        folderModel.navigateForward()
    }

    // Folder model
    FolderListModelWithHistory {
        id: folderModel
        folder: Qt.resolvedUrl(root.defaultFolder)
        caseSensitive: false
        nameFilters: root.extensions.map(ext => `*.${ext}`)
        showDirs: true
        showDotAndDotDot: false
        showOnlyReadable: true
        sortField: FolderListModel.Time
        sortReversed: false
        onCountChanged: debounceRebuildTimer.restart()
        onStatusChanged: {
            if (status === FolderListModel.Ready) debounceRebuildTimer.restart();
        }
    }

    onEffectiveDirectoryChanged: debounceRebuildTimer.restart()
    onSearchQueryChanged: debounceFilterTimer.restart()

    ListModel {
        id: wallpaperModel
    }

    FileView {
        id: orderFileView
        path: `${Directories.shellConfig}/wallpaper_order.json`
        watchChanges: false
        onLoaded: {
            try {
                const txt = orderFileView.text();
                if (txt && txt.trim().length > 0) {
                    root.orderMap = JSON.parse(txt);
                } else {
                    root.orderMap = {};
                }
            } catch (e) {
                console.log("[Wallpapers] Error parsing wallpaper_order.json:", e);
                root.orderMap = {};
            }
            root.orderLoaded = true;
            debounceRebuildTimer.restart();
        }
        onLoadFailed: (error) => {
            root.orderMap = {};
            root.orderLoaded = true;
            debounceRebuildTimer.restart();
        }
    }

    Connections {
        target: Config.options.wallpaperSelector ?? null
        function onSortModeChanged() {
            if (Config.options.wallpaperSelector?.sortMode && root.sortMode !== Config.options.wallpaperSelector.sortMode) {
                root.sortMode = Config.options.wallpaperSelector.sortMode;
                debounceFilterTimer.restart();
            }
        }
    }

    Connections {
        target: Config
        function onReadyChanged() {
            if (Config.ready) {
                if (Config.options.wallpaperSelector?.sortMode) {
                    root.sortMode = Config.options.wallpaperSelector.sortMode;
                }
                debounceRebuildTimer.restart();
            }
        }
    }

    function saveCustomOrder() {
        const jsonStr = JSON.stringify(root.orderMap, null, 2);
        if (orderFileView) {
            try {
                orderFileView.setText(jsonStr);
            } catch (e) {
                console.log("[Wallpapers] Failed to save wallpaper_order.json:", e);
            }
        }
        const filePath = `${Directories.shellConfig}/wallpaper_order.json`;
        Quickshell.execDetached(["bash", "-c", `mkdir -p '${Directories.shellConfig}' && cat << 'EOF' > '${filePath}.tmp' && mv '${filePath}.tmp' '${filePath}'\n${jsonStr}\nEOF`]);
    }

    function moveWallpaper(fromIndex, toIndex) {
        if (root.searchQuery.trim().length > 0) return;
        if (fromIndex < 0 || toIndex < 0 || fromIndex >= wallpaperModel.count || toIndex >= wallpaperModel.count || fromIndex === toIndex)
            return;

        wallpaperModel.move(fromIndex, toIndex, 1);
        root.sortMode = "custom";
        if (Config.options.wallpaperSelector) {
            Config.options.wallpaperSelector.sortMode = "custom";
        }
        Config.setNestedValue("wallpaperSelector.sortMode", "custom");

        const list = [];
        const paths = [];
        for (let i = 0; i < wallpaperModel.count; i++) {
            const it = wallpaperModel.get(i);
            list.push(it.fileName);
            if (it.filePath) paths.push(it.filePath);
        }
        const cleanDir = getCleanDirPath(folderModel.folder);
        root.orderMap[cleanDir] = list;
        root.wallpapers = paths;
        root.saveCustomOrder();
    }

    function moveToTop(index) {
        moveWallpaper(index, 0);
    }

    function moveToBottom(index) {
        moveWallpaper(index, wallpaperModel.count - 1);
    }

    function setSortMode(mode) {
        root.sortMode = mode;
        if (Config.options.wallpaperSelector) {
            Config.options.wallpaperSelector.sortMode = mode;
        }
        Config.setNestedValue("wallpaperSelector.sortMode", mode);
        applyFilter();
    }

    Timer {
        id: debounceRebuildTimer
        interval: 20
        repeat: false
        onTriggered: root.rebuildWallpaperModel()
    }

    Timer {
        id: debounceFilterTimer
        interval: 120
        repeat: false
        onTriggered: root.applyFilter()
    }

    function sortItems(items, mode, customList) {
        if (mode === "custom") {
            if (!customList || customList.length === 0) {
                return items.slice().sort((a, b) => {
                    if (a.fileIsDir !== b.fileIsDir) return a.fileIsDir ? -1 : 1;
                    return new Date(b.fileModified) - new Date(a.fileModified);
                });
            }
            const orderLookup = {};
            for (let i = 0; i < customList.length; i++) {
                orderLookup[customList[i]] = i;
            }
            const dirs = [];
            const orderedFiles = [];
            const remainingFiles = [];
            for (let i = 0; i < items.length; i++) {
                const it = items[i];
                if (it.fileIsDir) {
                    dirs.push(it);
                } else if (typeof orderLookup[it.fileName] !== "undefined") {
                    orderedFiles.push(it);
                } else {
                    remainingFiles.push(it);
                }
            }
            dirs.sort((a, b) => a.fileName.localeCompare(b.fileName, undefined, { numeric: true, sensitivity: "base" }));
            orderedFiles.sort((a, b) => orderLookup[a.fileName] - orderLookup[b.fileName]);
            remainingFiles.sort((a, b) => new Date(b.fileModified) - new Date(a.fileModified));
            return dirs.concat(orderedFiles, remainingFiles);
        } else if (mode === "name") {
            return items.slice().sort((a, b) => {
                if (a.fileIsDir !== b.fileIsDir) return a.fileIsDir ? -1 : 1;
                return a.fileName.localeCompare(b.fileName, undefined, { numeric: true, sensitivity: "base" });
            });
        } else if (mode === "name_rev") {
            return items.slice().sort((a, b) => {
                if (a.fileIsDir !== b.fileIsDir) return a.fileIsDir ? -1 : 1;
                return b.fileName.localeCompare(a.fileName, undefined, { numeric: true, sensitivity: "base" });
            });
        } else if (mode === "time") {
            return items.slice().sort((a, b) => {
                if (a.fileIsDir !== b.fileIsDir) return a.fileIsDir ? -1 : 1;
                return new Date(b.fileModified) - new Date(a.fileModified);
            });
        } else if (mode === "time_rev") {
            return items.slice().sort((a, b) => {
                if (a.fileIsDir !== b.fileIsDir) return a.fileIsDir ? -1 : 1;
                return new Date(a.fileModified) - new Date(b.fileModified);
            });
        } else if (mode === "size") {
            return items.slice().sort((a, b) => {
                if (a.fileIsDir !== b.fileIsDir) return a.fileIsDir ? -1 : 1;
                return (b.fileSize || 0) - (a.fileSize || 0);
            });
        } else if (mode === "size_rev") {
            return items.slice().sort((a, b) => {
                if (a.fileIsDir !== b.fileIsDir) return a.fileIsDir ? -1 : 1;
                return (a.fileSize || 0) - (b.fileSize || 0);
            });
        }
        return items;
    }

    property var allItems: []
    signal resultsUpdated()

    function normalizeText(text) {
        return String(text ?? "").toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "");
    }

    function searchKeyFor(name) {
        return root.normalizeText(name.replace(/\.[^.]+$/, "")).replace(/[_\-.]+/g, " ");
    }

    function scoreToken(key, token) {
        const index = key.indexOf(token);
        if (index >= 0) {
            const wordStart = index === 0 || key.charAt(index - 1) === " ";
            return 200 + (wordStart ? 60 : 0) - Math.min(index, 40) + Math.min(token.length, 12);
        }
        if (token.length < 3) return -1;
        let position = 0;
        let gaps = 0;
        let last = -1;
        for (let i = 0; i < token.length; i++) {
            const found = key.indexOf(token.charAt(i), position);
            if (found < 0) return -1;
            if (last >= 0) gaps += found - last - 1;
            last = found;
            position = found + 1;
        }
        return Math.max(1, 100 - gaps * 3 - token.length);
    }

    function scoreItem(key, tokens) {
        let total = 0;
        for (const token of tokens) {
            const score = root.scoreToken(key, token);
            if (score < 0) return -1;
            total += score;
        }
        return total;
    }

    function itemKey(item) {
        return item.filePath || item.fileName;
    }

    function syncModel(list) {
        const wanted = new Set(list.map(item => root.itemKey(item)));
        for (let i = wallpaperModel.count - 1; i >= 0; i--) {
            if (!wanted.has(root.itemKey(wallpaperModel.get(i)))) wallpaperModel.remove(i);
        }
        for (let target = 0; target < list.length; target++) {
            const item = list[target];
            const key = root.itemKey(item);
            if (target < wallpaperModel.count && root.itemKey(wallpaperModel.get(target)) === key) {
                const current = wallpaperModel.get(target);
                if (current.fileModified !== item.fileModified || current.fileSize !== item.fileSize) wallpaperModel.set(target, item);
                continue;
            }
            let found = -1;
            for (let j = target + 1; j < wallpaperModel.count; j++) {
                if (root.itemKey(wallpaperModel.get(j)) === key) {
                    found = j;
                    break;
                }
            }
            if (found >= 0) wallpaperModel.move(found, target, 1);
            else wallpaperModel.insert(target, item);
        }
    }

    function applyFilter() {
        const tokens = root.normalizeText(root.searchQuery).split(/\s+/).filter(token => token.length > 0);
        let sorted;
        if (tokens.length > 0) {
            const scored = [];
            for (const item of root.allItems) {
                const score = root.scoreItem(item.searchKey, tokens);
                if (score >= 0) scored.push({ item: item, score: score });
            }
            scored.sort((a, b) => b.score - a.score || a.item.fileName.localeCompare(b.item.fileName, undefined, { numeric: true, sensitivity: "base" }));
            sorted = scored.map(entry => entry.item);
        } else {
            const cleanDir = getCleanDirPath(folderModel.folder);
            const savedOrder = root.orderMap[cleanDir] || root.orderMap[cleanDir + "/"] || [];
            const effectiveMode = (root.sortMode === "custom" || (!root.sortMode && savedOrder.length > 0)) ? "custom" : root.sortMode;
            sorted = sortItems(root.allItems, effectiveMode, savedOrder);
        }

        if (root.themeMode === "dark" || root.themeMode === "light") {
            sorted = sorted.filter(item => {
                if (item.fileIsDir) return true;
                const lum = root.luminanceMap[item.filePath];
                return !lum || lum === root.themeMode;
            });
        }

        root.syncModel(sorted);
        root.wallpapers = sorted.filter(item => item.filePath && item.filePath.length).map(item => item.filePath);
        root.resultsUpdated();
    }

    Process {
        id: luminanceScanProc
        stdout: StdioCollector {
            onStreamFinished: {
                try {
                    const parsed = JSON.parse(text.trim() || "{}");
                    if (parsed && typeof parsed === "object") {
                        const merged = Object.assign({}, root.luminanceMap, parsed);
                        root.luminanceMap = merged;
                        root.applyFilter();
                    }
                } catch (e) {}
            }
        }
    }

    function scanLuminanceForItems(items) {
        const paths = items.filter(it => !it.fileIsDir && it.filePath && !root.luminanceMap[it.filePath]).map(it => it.filePath);
        if (paths.length === 0) return;
        luminanceScanProc.running = false;
        luminanceScanProc.command = ["python3", root.luminanceScriptPath].concat(paths);
        luminanceScanProc.running = true;
    }

    function rebuildWallpaperModel() {
        const count = folderModel.count;
        const items = [];
        for (let i = 0; i < count; i++) {
            const fn = folderModel.get(i, "fileName") || "";
            const fp = folderModel.get(i, "filePath") || "";
            const fu = (fp && fp.length) ? ("file://" + fp) : (folderModel.get(i, "fileUrl") || "");
            const modified = folderModel.get(i, "fileModified");
            items.push({
                fileName: fn,
                filePath: fp,
                fileUrl: fu,
                fileURL: fu,
                fileIsDir: Boolean(folderModel.get(i, "fileIsDir")),
                fileSize: folderModel.get(i, "fileSize") || 0,
                fileModified: modified ? modified.toString() : "",
                searchKey: root.searchKeyFor(fn)
            });
        }
        root.allItems = items;
        root.applyFilter();
        root.scanLuminanceForItems(items);
    }

    // Thumbnail generation
    function generateThumbnail(size: string) {
        if (!["normal", "large", "x-large", "xx-large"].includes(size)) throw new Error("Invalid thumbnail size");
        thumbgenProc.directory = root.directory
        thumbgenProc.running = false
        thumbgenProc.command = [
            "bash", "-c",
            `${thumbgenScriptPath} --size ${size} --machine_progress -d ${FileUtils.trimFileProtocol(root.directory)} || ${generateThumbnailsMagickScriptPath} --size ${size} -d ${FileUtils.trimFileProtocol(root.directory)}`,
        ]
        // console.log("[Wallpapers] Updating thumbnails with command ", thumbgenProc.command.join(" "))
        root.thumbnailGenerationProgress = 0
        thumbgenProc.running = true
    }
    Process {
        id: thumbgenProc
        property string directory
        stdout: SplitParser {
            onRead: data => {
                // print("thumb gen proc:", data)
                let match = data.match(/PROGRESS (\d+)\/(\d+)/)
                if (match) {
                    const completed = parseInt(match[1])
                    const total = parseInt(match[2])
                    root.thumbnailGenerationProgress = completed / total
                }
                match = data.match(/FILE (.+)/)
                if (match) {
                    const filePath = match[1]
                    root.thumbnailGeneratedFile(filePath)
                }
            }
        }
        onExited: (exitCode, exitStatus) => {
            // print("[Wallpapers] Thumbnail generation completed with exit code", exitCode)
            root.thumbnailGenerated(thumbgenProc.directory)
        }
    }

    IpcHandler {
        target: "wallpapers"

        function apply(path: string): void {
            root.apply(path);
        }

        function setSortMode(mode: string): void {
            root.setSortMode(mode);
        }

        function moveWallpaper(fromIndex: int, toIndex: int): void {
            root.moveWallpaper(fromIndex, toIndex);
        }
    }
}