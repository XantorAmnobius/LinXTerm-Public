import QtQuick
import QtQuick.Controls.Basic as Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
Basic.TextField {
    font.family:AppStyle.Typography.family
    font.weight:AppStyle.Typography.weight
    font.italic:AppStyle.Typography.italic
    font.hintingPreference:AppStyle.Typography.hinting
    renderType:AppStyle.Typography.renderType
    implicitHeight: AppStyle.Density.height
    Layout.maximumHeight: implicitHeight
    leftPadding: AppStyle.Density.padding; rightPadding: AppStyle.Density.padding
    topPadding: 3; bottomPadding: 3; font.pixelSize:AppStyle.Typography.px(12)
    // A screen reader is told the label beside the field, or the field's hint when there is none.
    property string nearLabel:""
    Accessible.name:nearLabel.length ? nearLabel : placeholderText
    // The Basic style's frame takes the theme's corners and border width.
    // Its border while typed in is the theme's own colour for that, if it has one; the Basic style's otherwise.
    Component.onCompleted:{
        nearLabel=AppStyle.Typography.labelBefore(this,true) || (placeholderText.length ? "" : AppStyle.Typography.groupOf(this))
        if(background && background.radius!==undefined){background.radius=Qt.binding(()=>AppStyle.Theme.radius("field",0))}
        if(background && background.border && background.border.color!==undefined){const field=this;background.border.color=Qt.binding(()=>field.edgeColour())}
    }
    // The Basic style's rule, with the theme's colour while typed in.
    function edgeColour(){
        if(activeFocus)return AppStyle.Theme.edgeOf("fieldFocus",palette.highlight)
        const access=Qt.styleHints.accessibility // Qt 6.10 and later.
        if(!access || typeof Qt.HighContrast==="undefined" || access.contrastPreference!==Qt.HighContrast)return palette.mid
        const t=enabled?0:0.5,a=palette.text,b=palette.base
        return Qt.rgba(a.r+(b.r-a.r)*t,a.g+(b.g-a.g)*t,a.b+(b.b-a.b)*t,1)
    }
}
