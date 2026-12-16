import QtQuick

/*
 * Composes the base desktop backdrop (wallpaper, blur, collage, centered
 * wallpaper) plus any strictly lower-stacked intersecting widgets (such as the
 * music visualizer or lower-z cards/stickers) into a cropped local item so
 * FrostedGlass and FastBlurred refract everything behind them without creating
 * recursive ShaderEffectSource dependencies.
 */
Item {
    id: root

    property Item baseBackdrop: null
    property var widgetCanvas: null
    property var ownerWidget: null
    property real overscan: 0
    property bool active: true
    property real trackX: 0
    property real trackY: 0

    readonly property Item coordRoot: widgetCanvas ?? baseBackdrop
    property point originInRoot: Qt.point(0, 0)

    function refreshOrigin() {
        if (!coordRoot || !active) return
        const pt = root.mapToItem(coordRoot, 0, 0)
        if (pt.x !== originInRoot.x || pt.y !== originInRoot.y)
            originInRoot = pt
    }

    readonly property var _ancestorGeom: {
        if (!active || !coordRoot) return []
        const sig = [root.x, root.y, root.width, root.height, trackX, trackY]
        for (let it = root.parent; it && it !== coordRoot; it = it.parent) {
            sig.push(it.x, it.y, it.width, it.height, it.scale)
        }
        return sig
    }

    on_AncestorGeomChanged: refreshOrigin()
    onCoordRootChanged: Qt.callLater(refreshOrigin)
    onActiveChanged: if (active) Qt.callLater(refreshOrigin)
    Component.onCompleted: Qt.callLater(refreshOrigin)

    readonly property real boxX: originInRoot.x
    readonly property real boxY: originInRoot.y
    readonly property real boxW: width
    readonly property real boxH: height

    readonly property var lowerWidgets: {
        if (!active || !widgetCanvas || boxW <= 0 || boxH <= 0) return []
        const list = widgetCanvas.registeredWidgets ?? []
        const owner = root.ownerWidget
        const ownerZ = owner ? owner.z : Infinity
        const ownerOrder = owner ? (owner.stackOrder ?? 0) : Infinity
        const bx = boxX
        const by = boxY
        const br = bx + boxW
        const bb = by + boxH
        const hits = []

        for (let i = 0; i < list.length; i++) {
            const w = list[i]
            if (!w || w === owner) continue
            if (!w.visible || w.opacity <= 0 || w.width <= 0 || w.height <= 0) continue
            if (w.parent && (!w.parent.visible || w.parent.opacity <= 0)) continue
            const wz = w.z
            const wOrder = w.stackOrder ?? 0
            if (owner && (wz > ownerZ || (wz === ownerZ && wOrder >= ownerOrder))) continue
            if (w.x >= br || w.x + w.width <= bx || w.y >= bb || w.y + w.height <= by) continue
            hits.push(w)
        }

        hits.sort((a, b) => {
            if (a.z !== b.z) return a.z - b.z
            return (a.stackOrder ?? 0) - (b.stackOrder ?? 0)
        })
        return hits
    }

    ShaderEffectSource {
        id: baseCapture
        readonly property real ix: Math.max(root.boxX, 0)
        readonly property real iy: Math.max(root.boxY, 0)
        readonly property real ir: Math.min(root.boxX + root.boxW, root.baseBackdrop ? root.baseBackdrop.width : 0)
        readonly property real ib: Math.min(root.boxY + root.boxH, root.baseBackdrop ? root.baseBackdrop.height : 0)
        readonly property real cw: Math.max(0, ir - ix)
        readonly property real ch: Math.max(0, ib - iy)

        x: ix - root.boxX
        y: iy - root.boxY
        width: cw
        height: ch
        sourceItem: root.baseBackdrop
        sourceRect: Qt.rect(ix, iy, cw, ch)
        live: true
        hideSource: false
        visible: root.active && root.baseBackdrop !== null && cw > 0 && ch > 0
    }

    Repeater {
        model: root.lowerWidgets
        delegate: ShaderEffectSource {
            required property var modelData
            readonly property real wx: modelData ? modelData.x : 0
            readonly property real wy: modelData ? modelData.y : 0
            readonly property real ww: modelData ? modelData.width : 0
            readonly property real wh: modelData ? modelData.height : 0
            readonly property real ix: Math.max(root.boxX, wx)
            readonly property real iy: Math.max(root.boxY, wy)
            readonly property real ir: Math.min(root.boxX + root.boxW, wx + ww)
            readonly property real ib: Math.min(root.boxY + root.boxH, wy + wh)
            readonly property real cw: Math.max(0, ir - ix)
            readonly property real ch: Math.max(0, ib - iy)

            x: ix - root.boxX
            y: iy - root.boxY
            width: cw
            height: ch
            sourceItem: modelData
            sourceRect: Qt.rect(ix - wx, iy - wy, cw, ch)
            opacity: modelData ? (modelData.opacity * (modelData.parent ? modelData.parent.opacity : 1)) : 0
            live: true
            hideSource: false
            visible: root.active && modelData !== null && cw > 0 && ch > 0
        }
    }
}
