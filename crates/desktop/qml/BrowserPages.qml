import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// The left panel for a browser tab: its pages, its favorites and its history.
ColumnLayout {
    id:panel
    objectName:"BrowserPages"
    spacing:2
    property var pane
    readonly property var tab:pane?pane.activeTab:null
    property string view:"pages"
    property string query:""
    property var rows:[]
    property int dropAt:-1
    property string note:""
    function refresh(){
        if(view==="pages" || !pane || !pane.hub)return
        const answer=pane.call("library",{kind:view,query:query})
        rows=answer.ok?answer.value.items:[]
    }
    onViewChanged:{query="";note="";refresh()}
    onQueryChanged:refresh()
    onVisibleChanged:if(visible)refresh()
    function openHere(url){if(tab)tab.open(url)}
    function openChrome(){
        const answer=pane.call("chrome_profiles",{})
        chromeDialog.profiles=answer.ok?answer.value.profiles:[]
        chromeDialog.problem=answer.ok?(answer.value.profiles.length?"":"No Chrome profile was found on this computer."):answer.error
        chromeDialog.open()
    }
    function importChrome(folder,favorites,history){
        const answer=pane.call("chrome_import",{folder:folder,favorites:favorites,history:history})
        if(!answer.ok)return answer.error
        note="Imported "+answer.value.favorites+" favorites and "+answer.value.history+" pages of history."
        refresh();return ""
    }
    RowLayout {
        Layout.fillWidth:true;Layout.margins:4;spacing:2
        Repeater {
            model:[{id:"pages",name:"Pages"},{id:"favorites",name:"Favorites"},{id:"history",name:"History"}]
            delegate:UiToolButton {
                required property var modelData
                objectName:"BrowserPanel-"+modelData.id
                Layout.fillWidth:true;implicitHeight:AppStyle.Density.height;text:modelData.name;checkable:true;checked:panel.view===modelData.id;onClicked:panel.view=modelData.id
            }
        }
    }
    IconButton {
        objectName:"BrowserNewPage";visible:panel.view==="pages" && !(panel.tab && panel.tab.chrome);Layout.fillWidth:true;Layout.margins:4;symbol:"add";text:"New page";enabled:!!panel.tab && !!panel.tab.page
        onClicked:panel.tab.newPage(panel.tab.startAddress)
    }
    UiLabel {objectName:"ChromeKeepsItsOwn";visible:!!panel.tab && panel.tab.chrome;Layout.fillWidth:true;Layout.margins:6;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aaaaaa");text:"This tab is your installed Chrome, which keeps its own tabs, bookmarks and history. The lists here are LinXTerm's own browser's."}
    UiTextField {visible:panel.view!=="pages";Layout.fillWidth:true;Layout.margins:4;selectByMouse:true;placeholderText:"Search";onTextChanged:panel.query=text}
    ListView {
        id:pageList;objectName:"BrowserPageList";visible:panel.view==="pages";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:panel.tab?panel.tab.order:[];boundsBehavior:Flickable.StopAtBounds
        delegate:Rectangle {
            id:row
            required property string modelData
            required property int index
            readonly property var page:panel.tab?panel.tab.pageViews[modelData]:null
            readonly property bool current:!!panel.tab && panel.tab.currentPage===modelData
            width:ListView.view.width;height:AppStyle.Density.rowHeight+4
            color:current?AppStyle.Theme.color("#3d4a55"):(hover.containsMouse?AppStyle.Theme.color("#2c3136"):"transparent")
            Rectangle {visible:panel.dropAt===row.index;anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top;height:2;color:AppStyle.Theme.color("#91b8c9")}
            MouseArea {
                id:hover;anchors.fill:parent;hoverEnabled:true
                onClicked:panel.tab.selectPage(row.modelData)
                onPositionChanged:function(mouse){if(pressed)panel.dropAt=Math.max(0,Math.min(pageList.count-1,Math.floor((mapToItem(pageList,mouse.x,mouse.y).y+pageList.contentY)/row.height)))}
                onReleased:{const to=panel.dropAt;panel.dropAt=-1;if(to>=0 && to!==row.index)panel.tab.movePage(row.index,to)}
                onCanceled:panel.dropAt=-1
            }
            RowLayout {
                anchors.fill:parent;anchors.leftMargin:6;anchors.rightMargin:2;spacing:4
                Image {Layout.preferredWidth:16;Layout.preferredHeight:16;sourceSize:Qt.size(16,16);source:row.page && String(row.page.icon).length?row.page.icon:AppStyle.Theme.icon("globe")}
                UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.color("#e6e6e6");text:row.page?(row.page.title||String(row.page.url)):"Opening…"}
                UiToolButton {
                    objectName:"BrowserPageMute";implicitWidth:44;implicitHeight:AppStyle.Density.height-2;font.pixelSize:AppStyle.Typography.px(10)
                    text:row.page && row.page.audioMuted?"Muted":"Mute";enabled:!!row.page
                    onClicked:row.page.audioMuted=!row.page.audioMuted
                }
                UiToolButton {objectName:"BrowserPageClose";implicitWidth:24;implicitHeight:AppStyle.Density.height-2;text:"×";enabled:!!panel.tab && panel.tab.order.length>1;onClicked:panel.tab.closePage(row.modelData)}
            }
        }
        ScrollBar.vertical:ScrollBar {}
    }
    ListView {
        objectName:"BrowserLibraryList";visible:panel.view!=="pages";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:panel.rows;boundsBehavior:Flickable.StopAtBounds
        delegate:ItemDelegate {
            id:entry
            required property var modelData
            width:ListView.view.width;height:AppStyle.Density.rowHeight+6;Accessible.name:AppStyle.Typography.textsIn(contentItem)
            ToolTip.visible:hovered;ToolTip.delay:800;ToolTip.text:modelData.url
            onClicked:panel.openHere(modelData.url)
            contentItem:RowLayout {
                spacing:4
                Column {
                    Layout.fillWidth:true;spacing:0
                    UiLabel {width:parent.width;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.color("#e6e6e6");text:entry.modelData.title||entry.modelData.url}
                    UiLabel {width:parent.width;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.color("#888888");font.pixelSize:AppStyle.Typography.px(9);text:entry.modelData.folder||entry.modelData.url}
                }
                UiToolButton {implicitWidth:24;implicitHeight:AppStyle.Density.height-2;text:"×";Accessible.name:"Remove";onClicked:{panel.pane.call(panel.view==="favorites"?"favorite_remove":"history_remove",{url:entry.modelData.url});panel.refresh()}}
            }
        }
        UiLabel {visible:!panel.rows.length;anchors.centerIn:parent;textFormat:Text.PlainText;color:AppStyle.Theme.color("#888888");text:panel.view==="favorites"?"No favorites yet":"No history"}
        ScrollBar.vertical:ScrollBar {}
    }
    UiLabel {visible:panel.note.length>0;Layout.fillWidth:true;Layout.margins:4;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(10);text:panel.note}
    UiLabel {visible:panel.view==="history" && !!panel.tab && !panel.tab.chrome && !panel.tab.keepsHistory;Layout.fillWidth:true;Layout.margins:4;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#888888");font.pixelSize:AppStyle.Typography.px(10);text:"This session adds nothing to history. Tick Keep history in its settings to change that."}
    RowLayout {
        visible:panel.view!=="pages";Layout.fillWidth:true;Layout.margins:4;spacing:4
        IconButton {objectName:"BrowserImportChrome";Layout.fillWidth:true;symbol:"import";text:"Import from Chrome…";onClicked:panel.openChrome()}
        IconButton {visible:panel.view==="history";symbol:"delete";text:"Clear";onClicked:{panel.pane.call("history_clear",{});panel.refresh()}}
    }
    UiDialog {
        id:chromeDialog;objectName:"BrowserChromeDialog"
        parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(460,parent?parent.width-40:460);title:"Import from Chrome"
        property var profiles:[]
        property string problem:""
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#cccccc");text:"Copies bookmarks and history from Chrome's files on this computer, once. It does not sync, and passwords and cookies are left alone."}
            UiComboBox {id:chromeProfile;objectName:"BrowserChromeProfile";Layout.fillWidth:true;model:chromeDialog.profiles.map(p=>p.name)}
            UiCheckBox {id:chromeFavorites;text:"Bookmarks, as favorites";checked:true}
            UiCheckBox {id:chromeHistory;text:"History";checked:true}
            UiLabel {visible:text.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#ff9a8a");text:chromeDialog.problem}
            RowLayout {
                Layout.alignment:Qt.AlignRight
                IconButton {objectName:"BrowserChromeImport";symbol:"import";text:"Import";enabled:chromeDialog.profiles.length>0;onClicked:{const problem=panel.importChrome(chromeDialog.profiles[chromeProfile.currentIndex].folder,chromeFavorites.checked,chromeHistory.checked);if(problem.length)chromeDialog.problem=problem;else chromeDialog.close()}}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:chromeDialog.close()}
            }
        }
    }
}
