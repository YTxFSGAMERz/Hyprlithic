import qs.services
import QtQuick
import Quickshell
import Quickshell.Io
import qs.modules.common
import qs.modules.common.functions

// From https://github.com/caelestia-dots/shell with modifications.
// License: GPLv3

Image {
    id: root
    required property var fileModelData
    asynchronous: true
    fillMode: Image.PreserveAspectFit

    source: {
        if (!fileModelData.fileIsDir)
            return SystemAppearance.iconPath("application-x-zerosize");

        if ([Directories.documents, Directories.downloads, Directories.music, Directories.pictures, Directories.videos].some(dir => FileUtils.trimFileProtocol(dir) === fileModelData.filePath))
            return SystemAppearance.iconPath(`folder-${fileModelData.fileName.toLowerCase()}`);

        return SystemAppearance.iconPath("inode-directory");
    }

    onStatusChanged: {
        if (status === Image.Error)
            source = SystemAppearance.iconPath("error");
    }

    Process {
        running: Boolean(root.fileModelData && !root.fileModelData.fileIsDir && root.fileModelData.filePath)
        command: ["file", "--mime", "-b", root.fileModelData?.filePath ?? ""]
        stdout: StdioCollector {
            onStreamFinished: {
                const raw = (text || "").trim();
                if (!raw || raw.startsWith("cannot open")) {
                    root.source = SystemAppearance.iconPath("application-x-zerosize", "image-missing");
                    return;
                }
                const mime = raw.split(";")[0].trim().replace("/", "-");
                root.source = Images.validImageTypes.some(t => mime === `image-${t}`)
                    ? root.fileModelData.fileUrl
                    : SystemAppearance.iconPath(mime, "image-missing");
            }
        }
    }
}
