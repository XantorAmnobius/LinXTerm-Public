import QtQuick
import QtQuick.Controls.Basic as Basic
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
Basic.ComboBox {
    property string placeholderText:""
    // A screen reader hears the label beside the box with its choice, such as "Save
    // session passwords, Ask each time", unless the box is given a name of its own.
    property string nearLabel:""
    Accessible.name:[nearLabel,displayText.length ? displayText : placeholderText].filter(part=>part.length).join(", ")
    font.family:AppStyle.Typography.family
    font.weight:AppStyle.Typography.weight
    font.italic:AppStyle.Typography.italic
    font.hintingPreference:AppStyle.Typography.hinting
    id: control
    implicitHeight: AppStyle.Density.height
    leftPadding: AppStyle.Density.padding; rightPadding:AppStyle.Density.padding+18
    topPadding: 3; bottomPadding: 3; font.pixelSize:AppStyle.Typography.px(12)
    contentItem:Basic.TextField {
        renderType:AppStyle.Typography.renderType
        padding:0;font:control.font;text:control.editable ? control.editText : control.displayText
        readOnly:!control.editable || control.down;autoScroll:control.editable;placeholderText:control.placeholderText
        Accessible.name:control.Accessible.name || control.placeholderText || control.displayText
        // Only an editable box's text is a stop of its own; otherwise Tab stops once, on the box.
        activeFocusOnTab:control.editable;enabled:control.editable
        inputMethodHints:control.inputMethodHints;validator:control.validator;selectByMouse:control.selectTextByMouse
        color:control.editable ? control.palette.text : control.palette.buttonText
        selectionColor:control.palette.highlight;selectedTextColor:control.palette.highlightedText
        verticalAlignment:Text.AlignVCenter;background:null
    }
    indicator:Canvas {
        x:control.mirrored ? control.leftPadding : control.width-width-AppStyle.Density.padding
        y:(control.height-height)/2;width:12;height:8
        opacity:control.enabled ? 1 : .4
        onPaint:{const c=getContext("2d");c.reset();c.strokeStyle=AppStyle.Theme.color("#d5dfe5");c.lineWidth=1.5;c.beginPath();c.moveTo(1,1);c.lineTo(6,6);c.lineTo(11,1);c.stroke()}
    }
    delegate: Basic.ItemDelegate {
        width: control.width; implicitHeight: AppStyle.Density.height
        text: AppStyle.Typography.plain(control.textAt(index)); font: control.font
        highlighted: control.highlightedIndex===index
        topPadding: 3; bottomPadding: 3
    }
    // The Basic style's frame takes the theme's corners.
    Component.onCompleted:{if(background && background.radius!==undefined)background.radius=Qt.binding(()=>AppStyle.Theme.radius("field",0));if(!nearLabel.length)nearLabel=AppStyle.Typography.labelBefore(control) || AppStyle.Typography.groupOf(control)}
}
