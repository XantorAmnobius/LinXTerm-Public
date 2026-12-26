import QtQuick
import QtWebEngine

// A VPN's web sign-in (SAML): the portal's or gateway's page, then the company's, in a profile of
// its own that keeps nothing once the page closes. Kept apart from the application's QML module,
// as the browser is, so that LinXTerm starts without the engine. A finished page that may end the
// sign-in is passed on with its address; LinXTerm believes it only from the portal's or gateway's
// own address.
WebEngineView {
    id:view
    objectName:"VpnSignInPage"
    required property var start
    signal seen(string address,string page)
    signal problem(string text)
    property int pages:0
    // The portal's own page, which the engine shows as a data: address: allowed once, as LinXTerm loads it.
    property bool ownPage:false
    profile:WebEngineProfile {offTheRecord:true}
    settings.pluginsEnabled:false
    settings.localContentCanAccessFileUrls:false
    settings.localContentCanAccessRemoteUrls:false
    settings.screenCaptureEnabled:false
    settings.fullScreenSupportEnabled:false
    settings.webRTCPublicInterfacesOnly:true
    function allowed(address,mainFrame){
        const scheme=String(address).split(":")[0].toLowerCase()
        if(scheme==="http"||scheme==="https"||scheme==="about")return true
        return !mainFrame&&(scheme==="data"||scheme==="blob")
    }
    Component.onCompleted:{
        // A portal's page that sends itself on, shown as from the portal; or the address to open.
        if(start.method==="post"){ownPage=true;loadHtml(start.html,start.url)}
        else url=start.url
    }
    onLoadingChanged:function(info){
        if(info.status===WebEngineView.LoadSucceededStatus){
            pages++
            const address=String(info.url)
            // World 1 is the application's own, whose script the page's scripts cannot change.
            runJavaScript("(function(){try{return new XMLSerializer().serializeToString(document)}catch(e){return ''}})()",1,function(text){
                if(typeof text==="string" && text.indexOf("saml-auth-status")>=0)view.seen(address,text)
            })
        }else if(info.status===WebEngineView.LoadFailedStatus && info.errorCode!==-3){
            problem((info.errorString||"This page could not be opened.")+" ("+info.errorCode+")")
        }
    }
    onNavigationRequested:function(request){
        const own=ownPage && request.isMainFrame && String(request.url).startsWith("data:text/html")
        ownPage=false
        if(own || allowed(request.url,request.isMainFrame))return
        if(request.reject)request.reject();else request.action=WebEngineNavigationRequest.IgnoreRequest
        problem("LinXTerm opens only http and https pages here.")
    }
    // A sign-in that opens another window stays in this one.
    onNewWindowRequested:function(request){if(allowed(request.requestedUrl,true))view.url=request.requestedUrl}
    onCertificateError:function(error){
        error.rejectCertificate()
        problem("This page's certificate is not trusted by this computer: "+error.description)
    }
    onRenderProcessTerminated:function(status,code){problem("The page stopped working ("+status+", "+code+"). Close this window and show the page again.")}
}
