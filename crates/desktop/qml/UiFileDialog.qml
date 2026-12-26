import QtQuick
import QtQuick.Window
import QtQuick.Dialogs as NativeDialogs
import app.linxterm

// A file or folder to open or save, chosen in LinXTerm's own picker (LocalPicker) rather than the
// system's dialog, in the window's look. It takes the place of QtQuick.Dialogs' FileDialog and
// FolderDialog: the same title, fileMode (NativeDialogs.FileDialog's values), nameFilters,
// defaultSuffix, selectedFile, selectedFiles and selectedFolder as file URLs, accepted() and
// rejected(). The picker's System dialog… opens the system's own, as before. Where no LinXTerm
// window is found to list folders through, the system's dialog opens instead.
Item {
    id:dialog
    visible:false;width:0;height:0
    property string title:""
    // 0 open a file, 1 open several, 2 save: NativeDialogs.FileDialog's OpenFile, OpenFiles, SaveFile.
    property int fileMode:0
    property var nameFilters:[]
    property string defaultSuffix:""
    property url selectedFile
    property var selectedFiles:[]
    property url selectedFolder
    property url currentFolder
    // UiFolderDialog: a folder rather than a file.
    property bool folders:false
    // The session manager whose actions list this computer's folders; found from the window when unset.
    // Not named manager: handlers written for the system's dialog call the window's manager by that name.
    property var listingManager:null
    signal accepted()
    signal rejected()
    readonly property bool shown:picker.visible

    function owner() {
        if (listingManager) return listingManager
        const window=dialog.Window.window
        return window ? (window.sessionManager || window.manager || null) : null
    }
    // A path on this computer as a file URL, each part escaped, and back.
    function toUrl(path) {
        const parts=String(path).replace(/\\/g,"/").split("/")
        return "file:///"+parts.filter((p,i)=>i>0 || p.length).map(p=>/^[A-Za-z]:$/.test(p)?p:encodeURIComponent(p)).join("/")
    }
    function toPath(url) {
        let text=String(url || "")
        if (!text.startsWith("file:")) return text
        text=decodeURIComponent(text.slice(5))
        // A network folder is file://server/share from the system's dialog, file:////server/share from ours.
        if (text.startsWith("///")) text=text.slice(2)
        // file:///C:/x is C:\x on Windows; file:///home/x is /home/x elsewhere.
        if (/^\/[A-Za-z]:/.test(text)) text=text.slice(1)
        return Qt.platform.os==="windows" ? text.replace(/\//g,"\\") : text
    }
    function open() {
        const m=owner()
        if (!m || !m.action) { system.show(); return }
        system.asked=false
        picker.manager=m
        picker.title=title
        picker.nameFilters=nameFilters || []
        picker.filterIndex=0
        picker.defaultSuffix=fileMode===2 ? defaultSuffix : ""
        picker.mode=folders ? "folder" : fileMode===2 ? "save" : fileMode===1 ? "files" : "open"
        picker.acceptText=folders ? "Choose folder" : fileMode===2 ? "Save" : "Open"
        // A name suggested beforehand, through selectedFile, starts the picker in its folder.
        const preset=toPath(fileMode===2 ? selectedFile : "")
        if (preset.length) {
            const at=Math.max(preset.lastIndexOf("/"),preset.lastIndexOf("\\"))
            picker.suggestedName=at>=0 ? preset.slice(at+1) : preset
            if (at>0) picker.folder=preset.slice(0,at)
        } else picker.suggestedName=""
        const start=toPath(currentFolder)
        if (start.length) picker.folder=start
        picker.show()
    }
    function close() { picker.close() }
    LocalPicker {
        id:picker
        objectName:"UiFilePicker"
        startPlace:"Home"
        // Closed without a choice, as Cancel or Escape close it, is a rejection.
        property bool chose:false
        onAboutToShow:chose=false
        onClosed:if(!chose && !system.asked) dialog.rejected()
        onPicked:function(paths) {
            chose=true
            if (dialog.folders) dialog.selectedFolder=dialog.toUrl(paths[0])
            else {
                dialog.selectedFiles=paths.map(p=>dialog.toUrl(p))
                dialog.selectedFile=dialog.selectedFiles[0]
            }
            dialog.accepted()
        }
        onSystemRequested:system.show()
    }
    // The system's own dialog, when asked for or when no picker can list folders.
    QtObject {
        id:system
        property bool asked:false
        function show() {
            asked=true
            const d=dialog.folders ? folderDialog : fileDialog
            d.title=dialog.title
            d.open()
        }
    }
    NativeDialogs.FileDialog {
        id:fileDialog
        fileMode:dialog.fileMode===2 ? NativeDialogs.FileDialog.SaveFile : dialog.fileMode===1 ? NativeDialogs.FileDialog.OpenFiles : NativeDialogs.FileDialog.OpenFile
        nameFilters:dialog.nameFilters && dialog.nameFilters.length ? dialog.nameFilters : ["All files (*)"]
        defaultSuffix:dialog.defaultSuffix
        onAccepted:{dialog.selectedFiles=selectedFiles;dialog.selectedFile=selectedFile;dialog.accepted()}
        onRejected:dialog.rejected()
    }
    NativeDialogs.FolderDialog {
        id:folderDialog
        onAccepted:{dialog.selectedFolder=selectedFolder;dialog.accepted()}
        onRejected:dialog.rejected()
    }
}
