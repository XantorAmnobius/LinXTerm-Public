import QtQuick
import QtWebEngine

// One page. See BrowserProfiles.qml for why this is not part of the application's QML module.
WebEngineView {
    id:view
    objectName:"BrowserEngine"
    signal stateChanged()
    signal certificateQuestion(var error)
    signal problem(string text)
    signal newPageRequested(string url)
    property int failures:0
    property int loads:0 // Input aimed at a screenshot is refused once the page has loaded again.
    property var agentGuard:null
    property double agentUntil:0 // Where an agent's input leads is checked against the approval list.
    property double agentPointed:0
    function allowed(address,mainFrame){
        const scheme=String(address).split(":")[0].toLowerCase()
        if(scheme==="http"||scheme==="https"||scheme==="about")return true
        return !mainFrame&&(scheme==="data"||scheme==="blob")
    }
    // The PDF viewer shows a PDF in the tab, as browsers do (off before, pages saw no viewer).
    settings.pluginsEnabled:true
    settings.pdfViewerEnabled:true
    settings.localContentCanAccessFileUrls:false
    settings.localContentCanAccessRemoteUrls:false
    settings.screenCaptureEnabled:false
    settings.fullScreenSupportEnabled:false
    settings.webRTCPublicInterfacesOnly:true
    settings.playbackRequiresUserGesture:true
    onUrlChanged:stateChanged()
    onTitleChanged:stateChanged()
    onLoadingChanged:function(info){
        if(info.status===WebEngineView.LoadStartedStatus)loads++
        if(info.status===WebEngineView.LoadFailedStatus && info.errorCode!==-3){
            failures++
            problem((info.errorString||"This page could not be opened.")+" ("+info.errorCode+")")
        }
        stateChanged()
    }
    onRenderProcessTerminated:function(status,code){problem("This page stopped working ("+status+", "+code+"). Reload to try again.")}
    onNavigationRequested:function(request){
        const opening=allowed(request.url,request.isMainFrame)
        const refusal=opening && request.isMainFrame && Date.now()<agentUntil && agentGuard?agentGuard(String(request.url)):""
        if(opening && !refusal)return
        if(request.reject)request.reject();else request.action=WebEngineNavigationRequest.IgnoreRequest
        problem(refusal||"LinXTerm opens only http and https pages.")
    }
    // A link meant for a new window opens as another page of this tab.
    onNewWindowRequested:function(request){
        if(allowed(request.requestedUrl,true))newPageRequested(String(request.requestedUrl))
    }
    // LinXTerm shows its own menu for a right-click, with icons, instead of the engine's plain one.
    // The engine keeps what was clicked, so the menu's choices use the engine's own actions later.
    signal menuWanted(var info)
    property int menus:0
    onContextMenuRequested:function(request){
        request.accepted=true
        menus++
        menuWanted({x:request.position.x,y:request.position.y,link:String(request.linkUrl||""),media:String(request.mediaUrl||""),
            mediaType:request.mediaType,selected:String(request.selectedText||""),editable:request.isContentEditable,edit:request.editFlags})
    }
    readonly property var webActions:({back:WebEngineView.Back,forward:WebEngineView.Forward,reload:WebEngineView.Reload,
        undo:WebEngineView.Undo,redo:WebEngineView.Redo,cut:WebEngineView.Cut,copy:WebEngineView.Copy,paste:WebEngineView.Paste,
        pastePlain:WebEngineView.PasteAndMatchStyle,selectAll:WebEngineView.SelectAll,copyLink:WebEngineView.CopyLinkToClipboard,
        saveLink:WebEngineView.DownloadLinkToDisk,copyImage:WebEngineView.CopyImageToClipboard,copyMedia:WebEngineView.CopyMediaUrlToClipboard,
        saveImage:WebEngineView.DownloadImageToDisk,saveMedia:WebEngineView.DownloadMediaToDisk})
    function act(name){
        if(!(name in webActions))return false
        triggerWebAction(webActions[name]);return true
    }
    onCertificateError:function(error){
        if(error.overridable){error.defer();certificateQuestion(error)}
        else{error.rejectCertificate();problem("This site's certificate cannot be trusted: "+error.description)}
    }
    // Camera, microphone, location and the rest stay off: nothing here asks a person about them.
    Connections {
        target:view
        ignoreUnknownSignals:true
        function onPermissionRequested(permission){permission.deny()}
        function onFeaturePermissionRequested(origin,feature){view.grantFeaturePermission(origin,feature,false)}
    }
}
