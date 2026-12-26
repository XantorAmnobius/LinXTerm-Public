import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import LinXTerm.Style 1.0 as AppStyle

// What an agent asks to run, in both approval windows. All of it can be read: when it is longer than
// its box there is a scroll bar, and a line beneath says how much follows, so that nothing can wait
// unseen at its end.
ColumnLayout {
    id:box
    property alias text:words.text
    property alias area:words
    property int most:180
    // For the window a person can reach with Tab, and its screen reader.
    property bool tabStop:false
    property string description
    readonly property real below:Math.max(0,page.contentHeight-page.height-page.contentY)
    readonly property int linesBelow:Math.ceil(below/Math.max(1,metrics.lineSpacing)-0.2)
    spacing:4
    FontMetrics {id:metrics;font:words.font}
    Rectangle {
        Layout.fillWidth:true;implicitHeight:Math.min(words.implicitHeight+10,box.most);color:AppStyle.Theme.color("#101010");border.color:AppStyle.Theme.color("#555555");clip:true
        Flickable {
            id:page;anchors.fill:parent;anchors.margins:5;contentWidth:width;contentHeight:words.implicitHeight;boundsBehavior:Flickable.StopAtBounds;clip:true
            readonly property bool longer:words.implicitHeight>box.most-10
            ScrollBar.vertical:ScrollBar {policy:page.longer?ScrollBar.AlwaysOn:ScrollBar.AlwaysOff}
            // The keys move the place in the text, and the page goes with it.
            function follow(place){if(place.y<contentY)contentY=Math.max(0,place.y);else if(place.y+place.height>contentY+height)contentY=Math.min(contentHeight-height,place.y+place.height-height)}
            TextEdit {
                id:words;width:page.width-14
                readOnly:true;selectByMouse:true;selectByKeyboard:true;activeFocusOnPress:false;textFormat:TextEdit.PlainText;wrapMode:TextEdit.WrapAnywhere
                color:AppStyle.Theme.color("#ffffff");font.family:"monospace";font.pixelSize:AppStyle.Typography.px(12)
                activeFocusOnTab:box.tabStop;Accessible.name:"What it asks to run";Accessible.description:box.description
                onCursorRectangleChanged:if(activeFocus)page.follow(cursorRectangle)
                onTextChanged:page.contentY=0
            }
        }
    }
    UiLabel {
        objectName:"AskedMore";visible:box.linesBelow>0;Layout.fillWidth:true;textFormat:Text.PlainText;wrapMode:Text.WordWrap;font.bold:true
        text:box.linesBelow===1?"One more line follows below. Scroll down before you answer.":box.linesBelow+" more lines follow below. Scroll down before you answer."
        color:AppStyle.Theme.color("#f5a0a0");font.pixelSize:AppStyle.Typography.px(11)
    }
}
