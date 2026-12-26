import QtQuick
import QtWebEngine

// An extension's own small page, the one its button opens in other browsers. It belongs to the
// extension and is shown only when a person asks for it; agents neither see nor use it.
WebEngineView {
    objectName:"BrowserExtensionPopup"
    settings.pluginsEnabled:false
    settings.localContentCanAccessFileUrls:false
    settings.screenCaptureEnabled:false
    settings.fullScreenSupportEnabled:false
    onNewWindowRequested:function(request){request.action=WebEngineNewWindowRequest.IgnoreRequest}
}
