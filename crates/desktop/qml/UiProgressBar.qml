import QtQuick
import QtQuick.Controls.Basic as Basic
import LinXTerm.Style 1.0 as AppStyle

// A progress bar in LinXTerm's colours: its fill is the theme's progress colour, or
// the one chosen in Configuration, Appearance; the track is the surface beneath it.
Basic.ProgressBar {
    id:bar
    implicitHeight:6
    implicitWidth:120
    background:Rectangle {
        implicitWidth:bar.implicitWidth;implicitHeight:bar.implicitHeight
        radius:height/2;color:AppStyle.Theme.alternateBase
        border.width:1;border.color:AppStyle.Theme.mid
    }
    contentItem:Item {
        implicitWidth:bar.implicitWidth;implicitHeight:bar.implicitHeight
        clip:true
        Rectangle {
            objectName:"ProgressFill"
            visible:!bar.indeterminate
            width:bar.visualPosition*parent.width;height:parent.height
            radius:height/2;color:AppStyle.Theme.progressFill
        }
        // Waiting without a known size: a short piece of the fill sweeps across.
        Rectangle {
            id:sweep
            visible:bar.indeterminate
            width:Math.max(12,parent.width/4);height:parent.height
            radius:height/2;color:AppStyle.Theme.progressFill
            XAnimator on x {from:-sweep.width;to:sweep.parent.width;duration:1100;loops:Animation.Infinite;running:bar.indeterminate && bar.visible}
        }
    }
}
