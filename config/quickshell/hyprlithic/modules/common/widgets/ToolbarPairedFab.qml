pragma ComponentBehavior: Bound
import QtQuick
import qs.modules.common

Item {
    id: root
    signal clicked(event: var)
    property alias iconText: fabWidget.iconText
    property alias baseSize: fabWidget.baseSize
    default property alias fabData: fabWidget.data
    property bool enableShadow: true
    property alias glass: fabWidget.glass
    property alias glassBlurSource: fabWidget.glassBlurSource
    property alias glassTintOpacity: fabWidget.glassTintOpacity
    property alias colOnBackground: fabWidget.colOnBackground

    implicitWidth: fabWidget.implicitWidth
    implicitHeight: fabWidget.implicitHeight

    StyledRectangularShadow {
        visible: root.enableShadow && !root.glass
        target: fabWidget
        radius: fabWidget.buttonRadius
    }

    FloatingActionButton {
        id: fabWidget
        onClicked: e => root.clicked(e)
        baseSize: 48
        colBackground: Appearance.colors.colTertiaryContainer
        colBackgroundHover: Appearance.colors.colTertiaryContainerHover
        colRipple: Appearance.colors.colTertiaryContainerActive
        colOnBackground: Appearance.colors.colOnTertiaryContainer
    }
}