import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A remote editor window, with each open file as a tab. Each tab keeps its own text, saving and
// questions; closing the window asks about every tab with unsaved text in turn. Tabs can be put
// in another order, and moved to another editor window or a new one, text and all.
Window {
    id:window
    required property var manager
    property var hub:null
    property var documents:[]
    property int currentIndex:0
    property bool closingAll:false
    /// Opens maximized when the last editor window was closed maximized.
    property bool startMaximized:false
    /// Each time the window is maximized or restored, so the next editor window can open the same way.
    signal placementChosen(bool maximized)
    function reportPlacement(){if(visible && (visibility===Window.Maximized || visibility===Window.Windowed))placementChosen(visibility===Window.Maximized)}
    onVisibilityChanged:reportPlacement()
    // Its first placement is set while it is made, before anyone listens.
    Component.onCompleted:{loadLanguages();readHelp();Qt.callLater(reportPlacement)}
    // The editor's languages, LinXTerm's with the person's own file over them, for every tab here.
    property var languages:({languages:[],colours:{},auto_indent:true,problem:null,path:""})
    function loadLanguages(){const r=JSON.parse(manager.action("editor_languages","{}"));if(r.ok)languages=r.value}
    function editLanguages(id){languagesPage.show(id)}
    function saveLanguages(text){
        const r=JSON.parse(manager.action("editor_languages_save",JSON.stringify({text:text})))
        if(r.ok)for(const w of hub?hub.editorWindows:[window])w.loadLanguages()
        return r
    }
    // AI help: whether a person chose a model, the same for every editor window.
    property var help:({active:false,label:"",outside:false,as_i_type:false})
    function readHelp(){const r=JSON.parse(manager.action("editor_help_state","{}"));if(r.ok)help=r.value}
    function loadHelp(){for(const w of hub?hub.editorWindows:[window])w.readHelp()}
    function setUpHelp(){helpPage.show()}
    readonly property var currentDocument:documents.length?documents[Math.min(currentIndex,documents.length-1)]:null
    signal emptied()
    title:currentDocument?currentDocument.title:"LinXTerm editor"
    width:Math.min(920,Screen.width-80);height:Math.min(640,Screen.height-80);visible:true;visibility:startMaximized || Qt.application.arguments.some(arg=>/^--[a-z-]+-test(?:=|$)/.test(arg))?Window.Maximized:Window.AutomaticVisibility;color:AppStyle.Theme.color("#1a1a1a");transientParent:null;objectName:"remoteEditor"
    // The whole palette, from LinXTerm's theme, so that no colour comes from the system theme.
    palette.window:AppStyle.Theme.window;palette.windowText:AppStyle.Theme.windowText;palette.base:AppStyle.Theme.base;palette.alternateBase:AppStyle.Theme.alternateBase;palette.text:AppStyle.Theme.windowText;palette.button:AppStyle.Theme.button;palette.buttonText:AppStyle.Theme.windowText;palette.brightText:AppStyle.Theme.brightText;palette.highlight:AppStyle.Theme.highlight;palette.highlightedText:AppStyle.Theme.highlightedText;palette.light:AppStyle.Theme.rowHighlight;palette.midlight:AppStyle.Theme.rowPressed;palette.mid:AppStyle.Theme.mid;palette.dark:AppStyle.Theme.edge;palette.shadow:AppStyle.Theme.shadow;palette.placeholderText:AppStyle.Theme.placeholderText;palette.toolTipBase:AppStyle.Theme.toolTipBase;palette.toolTipText:AppStyle.Theme.windowText;palette.link:AppStyle.Theme.link;palette.linkVisited:AppStyle.Theme.linkVisited
    palette.disabled.text:AppStyle.Theme.disabledText;palette.disabled.windowText:AppStyle.Theme.disabledText;palette.disabled.buttonText:AppStyle.Theme.disabledText;palette.disabled.placeholderText:AppStyle.Theme.disabledText
    Component {id:documentFactory;EditorDocument {}}
    Item {id:holder;visible:false}
    function show(document){const at=documents.indexOf(document);if(at>=0)currentIndex=at;raise();requestActivate();Qt.callLater(function(){if(document)document.focusText()})}
    /// Opens a file as a tab, or shows its tab if it is open already.
    function open(target,path){
        const found=documents.find(d=>d.target===target && (d.path===path || d.requestedPath===path))
        if(found){show(found);return found}
        // Made apart from the stack, which counts every child it has, then moved into its tab.
        const document=documentFactory.createObject(holder,{manager:window.manager,target:target,requestedPath:path,host:window,source:hub?hub.sourceName(target):""})
        if(!document)return null
        // Through host: the tab may have moved to another window since.
        document.activateRequested.connect(function(){document.host.show(document)})
        document.finished.connect(function(){document.host.remove(document)})
        documents=documents.concat([document]);currentIndex=documents.length-1
        show(document)
        return document
    }
    /// Takes a tab from another window, keeping its text and state.
    function adopt(document){
        document.parent=holder;document.host=window
        documents=documents.concat([document]);currentIndex=documents.length-1
        show(document)
    }
    /// Lets a tab go to another window, without closing it.
    function release(document){
        documents=documents.filter(d=>d!==document)
        if(currentIndex>=documents.length)currentIndex=Math.max(0,documents.length-1)
        if(!documents.length)emptied()
    }
    function moveTab(from,to){
        if(from<0 || from>=documents.length || to<0 || to>=documents.length || from===to)return
        const order=documents.slice(),moved=order.splice(from,1)[0];order.splice(to,0,moved)
        documents=order;currentIndex=to
    }
    readonly property var otherWindows:hub?hub.editorWindows.filter(w=>w!==window):[]
    function remove(document){
        const at=documents.indexOf(document);if(at<0)return
        documents=documents.filter(d=>d!==document)
        if(currentIndex>=documents.length)currentIndex=Math.max(0,documents.length-1)
        Qt.callLater(function(){document.destroy()})
        if(!documents.length){emptied();return}
        // Closing the window goes on to the next tab with unsaved text, if any.
        if(closingAll)Qt.callLater(function(){window.close()})
    }
    onClosing:function(close){
        const unsaved=documents.find(d=>d.dirty && !d.discard)
        if(unsaved){close.accepted=false;closingAll=true;unsaved.raiseUnsaved();return}
        closingAll=false
        const open=documents.slice();for(let i=0;i<open.length;i++)open[i].finished()
    }
    ColumnLayout {
        anchors.fill:parent;spacing:0
        TabBar {
            id:tabs;objectName:"EditorTabs";Layout.fillWidth:true;visible:window.documents.length>0;currentIndex:window.currentIndex
            onCurrentIndexChanged:if(currentIndex>=0 && currentIndex!==window.currentIndex){window.currentIndex=currentIndex;if(window.currentDocument)window.currentDocument.focusText()}
            background:Rectangle {color:AppStyle.Theme.color("#181818")}
            // Each tab: the file's name, where it comes from, and its full path on hover, as in Notepad++
            // or VS Code. A file of the same name from two places is told apart by its source.
            Repeater {id:tabRepeater;model:window.documents
                TabButton {
                    id:tab
                    required property var modelData
                    required property int index
                    readonly property string nameText:modelData.tabTitle
                    readonly property string sourceText:modelData.source.length?modelData.safe(modelData.source):""
                    readonly property string tipText:(sourceText.length?sourceText+": ":"")+modelData.shownPath
                    width:Math.min(implicitWidth,320)
                    ToolTip.visible:hovered;ToolTip.delay:500;ToolTip.text:tipText
                    TapHandler {acceptedButtons:Qt.RightButton;onTapped:{tabMenu.document=modelData;tabMenu.at=index;tabMenu.popup()}}
                    contentItem:RowLayout {spacing:6
                        Text {text:tab.nameText;color:index===window.currentIndex?AppStyle.Theme.color("#ffffff"):AppStyle.Theme.color("#a8a8a8");elide:Text.ElideMiddle;Layout.fillWidth:true;Layout.minimumWidth:40;font.pixelSize:AppStyle.Typography.px(12);textFormat:Text.PlainText}
                        Text {objectName:"EditorTabSource";visible:tab.sourceText.length>0;text:tab.sourceText;color:index===window.currentIndex?AppStyle.Theme.color("#8fb8d4"):AppStyle.Theme.color("#7a8a96");elide:Text.ElideRight;Layout.maximumWidth:130;font.pixelSize:AppStyle.Typography.px(11);textFormat:Text.PlainText}
                        UiToolButton {objectName:"EditorTabClose";text:"\u00d7";implicitWidth:20;implicitHeight:20;onClicked:modelData.close()}
                    }
                    background:Rectangle {color:index===window.currentIndex?AppStyle.Theme.color("#333a40"):AppStyle.Theme.color("#1c1c1c");border.color:AppStyle.Theme.color("#3a3a3a")
                        Rectangle {visible:index===window.currentIndex;anchors.left:parent.left;anchors.right:parent.right;anchors.bottom:parent.bottom;height:2;color:AppStyle.Theme.color("#6fb3e8")}
                    }
                }
            }
        }
        EditorLanguagesDialog {id:languagesPage;host:window}
        EditorHelpDialog {id:helpPage;host:window}
        IconMenu {id:tabMenu;property var document:null;property int at:0
            MenuItem {text:"Move left";enabled:tabMenu.at>0;onTriggered:window.moveTab(tabMenu.at,tabMenu.at-1)}
            MenuItem {text:"Move right";enabled:tabMenu.at<window.documents.length-1;onTriggered:window.moveTab(tabMenu.at,tabMenu.at+1)}
            MenuSeparator {}
            MenuItem {objectName:"EditorTabNewWindow";text:"Move to a new window";enabled:window.hub!==null && window.documents.length>1;onTriggered:window.hub.moveEditor(tabMenu.document,null)}
            Repeater {model:window.otherWindows
                MenuItem {required property var modelData;required property int index;text:AppStyle.Typography.plain("Move to window "+(index+1)+(modelData.currentDocument?": "+modelData.currentDocument.tabTitle:""));onTriggered:window.hub.moveEditor(tabMenu.document,modelData)}
            }
        }
        Shortcut {sequences:["Ctrl+Shift+PgUp"];onActivated:window.moveTab(window.currentIndex,window.currentIndex-1)}
        Shortcut {sequences:["Ctrl+Shift+PgDown"];onActivated:window.moveTab(window.currentIndex,window.currentIndex+1)}
        StackLayout {
            id:stack;Layout.fillWidth:true;Layout.fillHeight:true;currentIndex:window.currentIndex
            Repeater {model:window.documents
                Item {
                    required property var modelData
                    required property int index
                    Component.onCompleted:{modelData.parent=this;modelData.anchors.fill=this}
                    Binding {target:modelData;property:"current";value:index===window.currentIndex}
                }
            }
        }
    }
}
