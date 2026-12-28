#include "rdp_linux.h"
#include "rdp_display.h"
#include "rdp_agent.h"
#ifdef LINXTERM_FREERDP
#include <QClipboard>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQuickImageProvider>
#include <QQuickWindow>
#include <QRect>
#include <QScreen>
#include <QStandardPaths>
#include <QtEndian>
#include <atomic>
#include <algorithm>
#include <cstring>
#include <condition_variable>
#include <chrono>
#include <deque>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <thread>
#include <vector>
#include <freerdp/client.h>
#include <freerdp/error.h>
#include <freerdp/client/cmdline.h>
#include <freerdp/client/cliprdr.h>
#include <freerdp/client/disp.h>
#include <freerdp/gdi/gdi.h>
#include <freerdp/gdi/gfx.h>
#include <freerdp/version.h>
#include <freerdp/svc.h>
#include <freerdp/channels/channels.h>
#include <cstring>
#include <map>
#include <string>
#include <winpr/synch.h>

namespace linxterm_linux_rdp {
// The remote desktop on every screen may be as wide as the screens side by side.
constexpr int MaxWidth=8192, MaxHeight=4608, MaxInput=256, MaxText=262144, MostMonitors=16;
struct Session;
struct Context { rdpClientContext common; Session* owner; };
struct Session {
    QJsonObject options;
    // A fresh copy of the file helper to share with this connection, when its file panel is on.
    QString helperFolder;
    std::mutex mutex, lifeMutex;
    std::recursive_mutex channelMutex;
    std::condition_variable trustReady;
    QImage frame;
    bool frameContent=false;
    quint64 serial=0, generation=0, trustToken=0;
    // The picture asked for again. A person's request, the window shown again, or input
    // that brought no new picture within a moment, for a picture that stopped changing although the
    // remote computer still took clicks.
    std::atomic<bool> refreshWanted{false};
    std::chrono::steady_clock::time_point lastFrame=std::chrono::steady_clock::now(), lastInput;
    quint64 serialAtInput=0, refreshes=0;
    bool inputWatch=false;
    QString state="ready", message="Ready to connect.", localClipboard, remoteClipboard;
    QJsonObject certificate;
    std::deque<QJsonObject> input;
    QSize requestedSize{1280,720};
    // The size the tab asks for, kept while the desktop is on every screen, to return to.
    QSize tabSize{1280,720};
    QSize agentSize;
    // Every screen of this computer, each a monitor of the remote desktop's, in device pixels from
    // the screens' top left; empty while it is in its tab. The monitor at 0,0 is the main one.
    std::vector<QRect> monitors;
    std::vector<int> monitorScreens;
    bool allScreens=false;
    // How many monitors the last layout sent had.
    int sentMonitors=1;
    std::chrono::steady_clock::time_point sizeChanged=std::chrono::steady_clock::now();
    UINT resizeError=CHANNEL_RC_OK;
    int resizeAttempts=0,targetAttempts=0;
    bool visible=false, fit=true, trustPending=false, trustAccept=false, trustRemember=false, remoteClipboardPending=false;
    bool clipboardEnabled=false, clipboardReady=false, resizeReady=false, dynamic=false;
    // The scale chosen for the session (0: this display's, as the viewport last said), and the layout.
    int remoteScale=0, displayScale=100, desktopScale=100, deviceScale=100;
    UINT32 keyboardLayout=0;
    bool authenticationFailed=false;
    /// The remote computer ended the session on purpose, so it is not connected again.
    bool endedThere=false;
    std::atomic<bool> stop{false}, done{true};
    std::thread worker;
    freerdp* instance=nullptr; // lifeMutex protects use by the GUI's cancellation path.
    CliprdrClientContext* clip=nullptr; // Protocol thread only.
    DispClientContext* display=nullptr;
    std::set<UINT16> pressed;
    UINT16 mouseButtons=0, mouseX=0, mouseY=0;
    int authRequests=0;
    // A gateway's route for this connection, a fixed size, and not connecting when the
    // certificate cannot be checked.
    QJsonObject route;
    QSize fixedSize;
    bool refuseUnchecked=false, refusedCertificate=false;
    explicit Session(QJsonObject value): options(std::move(value)) {
        auto settings=options.value("settings").toObject();
        const auto more=settings.value("options").toObject();
        refuseUnchecked=more.value("server_check").toString()==QLatin1String("refuse");
        const auto size=more.value("resolution").toArray();
        if(size.size()==2) fixedSize=QSize(size.at(0).toInt(),size.at(1).toInt());
        clipboardEnabled=settings.value("clipboard").toBool(true);
        dynamic=settings.value("dynamic_resolution").toBool(true);
        remoteScale=settings.value("remote_scale").toInt(0);
        keyboardLayout=settings.value("keyboard_layout").toString().toUInt(nullptr,16);
    }
    /// The scale to send: chosen, or the display's, with the device scale Windows takes beside it.
    void chooseScale() {
        desktopScale=std::clamp(remoteScale>0?remoteScale:displayScale,100,500);
        deviceScale=desktopScale<125?100:desktopScale<175?140:180;
    }
    void status(const QString& value,const QString& text) {
        std::lock_guard<std::mutex> lock(mutex); state=value; message=text;
    }
    void cancel() {
        stop=true; trustReady.notify_all();
        std::lock_guard<std::mutex> life(lifeMutex);
        if(instance && instance->context) freerdp_abort_connect_context(instance->context);
    }
    ~Session() { cancel(); if(worker.joinable()) worker.join(); }
};
std::mutex registryMutex;
std::map<QString,std::shared_ptr<Session>> sessions;
std::vector<std::shared_ptr<Session>> retired;
std::shared_ptr<Session> lookup(const QString& id) {
    std::lock_guard<std::mutex> lock(registryMutex);
    auto found=sessions.find(id); return found==sessions.end()?nullptr:found->second;
}
void reap() {
    for(auto it=retired.begin();it!=retired.end();) {
        if((*it)->done) it=retired.erase(it); else ++it;
    }
}
void close(const QString& id) {
    std::shared_ptr<Session> value;
    { std::lock_guard<std::mutex> lock(registryMutex); auto it=sessions.find(id); if(it==sessions.end()) return; value=it->second; sessions.erase(it); }
    value->cancel(); retired.push_back(std::move(value)); reap();
}
void closeAll() {
    { std::lock_guard<std::mutex> lock(registryMutex); for(auto& item:sessions) retired.push_back(item.second); sessions.clear(); }
    for(auto& value:retired) value->cancel();
    // Cancellation wakes certificate waits and FreeRDP's socket waits before joining.
    retired.clear();
}
Session* owner(rdpContext* context) { return reinterpret_cast<Context*>(context)->owner; }
DWORD certificate(freerdp* instance,const char* host,UINT16 port,const char* common,const char* subject,const char* issuer,const char* fingerprint,DWORD flags) {
    auto* value=owner(instance->context); std::unique_lock<std::mutex> lock(value->mutex);
    if(value->stop) return 0;
    // A session set not to connect when the certificate cannot be checked asks no one.
    if(value->refuseUnchecked) { value->refusedCertificate=true; return 0; }
    value->trustPending=true; value->trustAccept=false; value->trustRemember=false; ++value->trustToken;
    value->certificate=QJsonObject{{"host",QString::fromUtf8(host)},{"port",port},{"subject",QString::fromUtf8(subject)},
        {"issuer",QString::fromUtf8(issuer)},{"common_name",QString::fromUtf8(common)},{"fingerprint",QString::fromUtf8(fingerprint)},
        {"changed",bool(flags&VERIFY_CERT_FLAG_CHANGED)},{"request_id",double(value->trustToken)}};
    value->state="certificate"; value->message="Verify the remote computer's certificate.";
    value->trustReady.wait(lock,[value]{return value->stop || !value->trustPending;});
    value->certificate={};
    // 2 trusts this connection only. 1 also keeps the certificate in FreeRDP's store, in LinXTerm's data
    // folder, but only when the person chose Remember: then the next connection checks against it, and
    // a different certificate comes back here marked as changed.
    return !value->stop && value->trustAccept ? (value->trustRemember ? 1 : 2) : 0;
}
DWORD changedCertificate(freerdp* instance,const char* host,UINT16 port,const char* common,const char* subject,const char* issuer,
                         const char* fingerprint,const char*,const char*,const char*,DWORD flags) {
    return certificate(instance,host,port,common,subject,issuer,fingerprint,flags|VERIFY_CERT_FLAG_CHANGED);
}
BOOL authenticate(freerdp* instance,char** username,char** password,char**) {
    auto* value=owner(instance->context);
    if(++value->authRequests==1 && username && *username && **username && password && *password) return TRUE;
    value->status("error","The server needs different credentials. Disconnect and reconnect to enter them.");
    return FALSE; // Never fall back to a terminal prompt or log a credential.
}
#if FREERDP_VERSION_MINOR >= 25
BOOL authenticateEx(freerdp* instance,char** user,char** password,char** domain,rdp_auth_reason) {
    return authenticate(instance,user,password,domain);
}
#endif
BOOL paint(rdpContext* context) {
    auto* value=owner(context); const auto* gdi=context->gdi;
    if(!gdi || !gdi->primary_buffer || gdi->width<=0 || gdi->height<=0 || gdi->width>MaxWidth || gdi->height>MaxHeight) return FALSE;
    QImage copy(gdi->primary_buffer,int(gdi->width),int(gdi->height),int(gdi->stride),QImage::Format_RGB32);
    // A size acknowledgment can precede the server's first real desktop paint.
    // Expose a cheap diagnostic; never suppress uniform desktops in the UI.
    bool content=false;const auto first=copy.pixel(0,0);
    for(int y=0;y<copy.height() && !content;y+=std::max(1,copy.height()/16))
        for(int x=0;x<copy.width();x+=std::max(1,copy.width()/16)) if(copy.pixel(x,y)!=first) {content=true;break;}
    std::lock_guard<std::mutex> lock(value->mutex); value->frame=copy.copy();value->frameContent=content; ++value->serial;value->lastFrame=std::chrono::steady_clock::now();
    return !value->frame.isNull();
}
BOOL resize(rdpContext* context) {
    const UINT32 width=freerdp_settings_get_uint32(context->settings,FreeRDP_DesktopWidth), height=freerdp_settings_get_uint32(context->settings,FreeRDP_DesktopHeight);
    if(width<1 || height<1 || width>MaxWidth || height>MaxHeight) return FALSE;
    return gdi_resize(context->gdi,width,height);
}
UINT advertiseClipboard(CliprdrClientContext* clip) {
    CLIPRDR_FORMAT format{}; format.formatId=CF_UNICODETEXT;
    CLIPRDR_FORMAT_LIST list{}; list.numFormats=1; list.formats=&format;
    return clip->ClientFormatList(clip,&list);
}
UINT clipboardReady(CliprdrClientContext* clip,const CLIPRDR_MONITOR_READY*) {
    auto* value=static_cast<Session*>(clip->custom);
    CLIPRDR_GENERAL_CAPABILITY_SET general{}; general.capabilitySetType=CB_CAPSTYPE_GENERAL;
    general.capabilitySetLength=12; general.version=CB_CAPS_VERSION_2; general.generalFlags=CB_USE_LONG_FORMAT_NAMES;
    CLIPRDR_CAPABILITIES caps{}; caps.cCapabilitiesSets=1; caps.capabilitySets=reinterpret_cast<CLIPRDR_CAPABILITY_SET*>(&general);
    const UINT result=clip->ClientCapabilities(clip,&caps); if(result) return result;
    {std::lock_guard<std::mutex> lock(value->mutex); value->clipboardReady=true;}
    return advertiseClipboard(clip);
}
UINT clipboardFormats(CliprdrClientContext* clip,const CLIPRDR_FORMAT_LIST* list) {
    CLIPRDR_FORMAT_LIST_RESPONSE response{}; response.common.msgFlags=CB_RESPONSE_OK;
    UINT result=clip->ClientFormatListResponse(clip,&response); if(result) return result;
    for(UINT32 i=0;i<list->numFormats;i++) if(list->formats[i].formatId==CF_UNICODETEXT) {
        CLIPRDR_FORMAT_DATA_REQUEST request{}; request.requestedFormatId=CF_UNICODETEXT;
        return clip->ClientFormatDataRequest(clip,&request);
    }
    return CHANNEL_RC_OK;
}
UINT clipboardRequest(CliprdrClientContext* clip,const CLIPRDR_FORMAT_DATA_REQUEST* request) {
    auto* value=static_cast<Session*>(clip->custom); QString text;
    {std::lock_guard<std::mutex> lock(value->mutex); text=value->localClipboard;}
    CLIPRDR_FORMAT_DATA_RESPONSE response{}; QByteArray bytes;
    if(request->requestedFormatId==CF_UNICODETEXT && text.size()<=MaxText) {
        bytes.resize((text.size()+1)*2);
        for(qsizetype i=0;i<text.size();i++) qToLittleEndian<quint16>(text.at(i).unicode(),bytes.data()+i*2);
        bytes[bytes.size()-2]=0; bytes[bytes.size()-1]=0;
        response.common.msgFlags=CB_RESPONSE_OK; response.common.dataLen=UINT32(bytes.size()); response.requestedFormatData=reinterpret_cast<const BYTE*>(bytes.constData());
    } else response.common.msgFlags=CB_RESPONSE_FAIL;
    return clip->ClientFormatDataResponse(clip,&response);
}
UINT clipboardResponse(CliprdrClientContext* clip,const CLIPRDR_FORMAT_DATA_RESPONSE* response) {
    if(!(response->common.msgFlags&CB_RESPONSE_OK) || response->common.dataLen>MaxText*2 || response->common.dataLen%2 || !response->requestedFormatData) return CHANNEL_RC_OK;
    QString text; text.reserve(int(response->common.dataLen/2));
    for(UINT32 i=0;i<response->common.dataLen;i+=2) { const auto c=qFromLittleEndian<quint16>(response->requestedFormatData+i); if(!c) break; text.append(QChar(c)); }
    auto* value=static_cast<Session*>(clip->custom); std::lock_guard<std::mutex> lock(value->mutex);
    value->remoteClipboard=text; value->remoteClipboardPending=true; return CHANNEL_RC_OK;
}
UINT displayCaps(DispClientContext* display,UINT32 monitors,UINT32,UINT32) {
    auto* value=static_cast<Session*>(display->custom);
    std::lock_guard<std::mutex> lock(value->mutex);
    // Opened again, as when the remote session comes back: what was asked before went to the session that is gone.
    value->resizeReady=monitors>0;value->targetAttempts=0;return CHANNEL_RC_OK;
}
void channelConnected(void* context,const ChannelConnectedEventArgs* event) {
    auto* value=owner(static_cast<rdpContext*>(context));
    std::lock_guard<std::recursive_mutex> channel(value->channelMutex);
    if(!strcmp(event->name,"cliprdr") && value->clipboardEnabled) {
        value->clip=static_cast<CliprdrClientContext*>(event->pInterface); auto* clip=value->clip;
        clip->custom=value; clip->MonitorReady=clipboardReady; clip->ServerFormatList=clipboardFormats;
        clip->ServerFormatDataRequest=clipboardRequest; clip->ServerFormatDataResponse=clipboardResponse;
    } else if(!strcmp(event->name,RDPGFX_DVC_CHANNEL_NAME)) {
        if(!gdi_graphics_pipeline_init(static_cast<rdpContext*>(context)->gdi,static_cast<RdpgfxClientContext*>(event->pInterface)))
            value->status("error","Cannot initialize the remote graphics pipeline.");
    } else if(!strcmp(event->name,DISP_DVC_CHANNEL_NAME)) {
        value->display=static_cast<DispClientContext*>(event->pInterface);
        value->display->custom=value;value->display->DisplayControlCaps=displayCaps;
    }
}
void channelDisconnected(void* context,const ChannelDisconnectedEventArgs* event) {
    auto* value=owner(static_cast<rdpContext*>(context));
    std::lock_guard<std::recursive_mutex> channel(value->channelMutex);
    std::lock_guard<std::mutex> lock(value->mutex);
    if(!strcmp(event->name,"cliprdr")) { value->clip=nullptr; value->clipboardReady=false; }
    if(!strcmp(event->name,DISP_DVC_CHANNEL_NAME)) { value->display=nullptr; value->resizeReady=false; }
    if(!strcmp(event->name,RDPGFX_DVC_CHANNEL_NAME)) gdi_graphics_pipeline_uninit(static_cast<rdpContext*>(context)->gdi,static_cast<RdpgfxClientContext*>(event->pInterface));
}
}
extern "C" void linxterm_rdp_channel_event(const char* tab,int kind,const unsigned char* data,size_t length);
namespace linxterm_linux_rdp {
// The file helper's static virtual channel, loaded with this connection's other channels.
namespace files {
constexpr int Opened=1,Data=2,Sent=3,Closed=4;
struct Channel { CHANNEL_ENTRY_POINTS_FREERDP_EX points{}; LPVOID init=nullptr; DWORD open=0; bool opened=false; std::string tab; };
std::mutex lock;
std::map<std::string,std::shared_ptr<Channel>> byTab;
VOID VCAPITYPE openEvent(LPVOID user,DWORD,UINT event,LPVOID data,UINT32 length,UINT32,UINT32) {
    auto* channel=static_cast<Channel*>(user);
    if(event==CHANNEL_EVENT_DATA_RECEIVED) linxterm_rdp_channel_event(channel->tab.c_str(),Data,static_cast<const unsigned char*>(data),length);
    else if(event==CHANNEL_EVENT_WRITE_COMPLETE || event==CHANNEL_EVENT_WRITE_CANCELLED) {
        auto* buffer=static_cast<std::vector<unsigned char>*>(data);const auto size=buffer?buffer->size():0;delete buffer;
        linxterm_rdp_channel_event(channel->tab.c_str(),Sent,nullptr,size);
    }
}
VOID VCAPITYPE initEvent(LPVOID user,LPVOID init,UINT event,LPVOID,UINT) {
    auto* channel=static_cast<Channel*>(user);
    if(event==CHANNEL_EVENT_CONNECTED) {
        char name[]="LXTFILE";DWORD open=0;
        if(channel->points.pVirtualChannelOpenEx(init,&open,name,openEvent)!=CHANNEL_RC_OK) return;
        {std::lock_guard<std::mutex> guard(lock);channel->open=open;channel->opened=true;}
        linxterm_rdp_channel_event(channel->tab.c_str(),Opened,nullptr,0);
    } else if(event==CHANNEL_EVENT_DISCONNECTED) {
        bool was=false;{std::lock_guard<std::mutex> guard(lock);was=channel->opened;channel->opened=false;}
        if(was) linxterm_rdp_channel_event(channel->tab.c_str(),Closed,nullptr,0);
    } else if(event==CHANNEL_EVENT_TERMINATED) {
        std::lock_guard<std::mutex> guard(lock);
        const auto found=byTab.find(channel->tab);
        if(found!=byTab.end() && found->second.get()==channel) byTab.erase(found);
    }
}
BOOL VCAPITYPE entry(PCHANNEL_ENTRY_POINTS_EX given,PVOID init) {
    auto* points=reinterpret_cast<CHANNEL_ENTRY_POINTS_FREERDP_EX*>(given);
    auto* session=static_cast<Session*>(points->pExtendedData);
    auto channel=std::make_shared<Channel>();
    std::memcpy(&channel->points,given,std::min<size_t>(given->cbSize,sizeof(channel->points)));
    channel->init=init;channel->tab=session->options.value("id").toString().toStdString();
    CHANNEL_DEF definition{};std::strcpy(definition.name,"LXTFILE");definition.options=CHANNEL_OPTION_INITIALIZED|CHANNEL_OPTION_ENCRYPT_RDP;
    if(channel->points.pVirtualChannelInitEx(channel.get(),nullptr,init,&definition,1,VIRTUAL_CHANNEL_VERSION_WIN2000,initEvent)!=CHANNEL_RC_OK) return FALSE;
    std::lock_guard<std::mutex> guard(lock);byTab[channel->tab]=channel;
    return TRUE;
}
}
}
extern "C" int linxterm_rdp_channel_write(const char* tab,const unsigned char* data,size_t length) {
    using namespace linxterm_linux_rdp::files;
    std::shared_ptr<Channel> channel;
    {std::lock_guard<std::mutex> guard(lock);const auto found=byTab.find(tab);if(found==byTab.end()||!found->second->opened) return 1;channel=found->second;}
    auto* buffer=new std::vector<unsigned char>(data,data+length);
    const auto result=channel->points.pVirtualChannelWriteEx(channel->init,channel->open,buffer->data(),ULONG(buffer->size()),buffer);
    if(result!=CHANNEL_RC_OK){delete buffer;return int(result);}
    return 0;
}
namespace linxterm_linux_rdp {
/// What the remote computer said when it ended the session on purpose; empty for anything else.
static QString ended_there(UINT32 reason) {
    switch(reason) {
    case ERRINFO_LOGOFF_BY_USER: case ERRINFO_RPC_INITIATED_LOGOFF: return QStringLiteral("You signed out of the remote computer.");
    case ERRINFO_RPC_INITIATED_DISCONNECT: case ERRINFO_RPC_INITIATED_DISCONNECT_BY_USER: return QStringLiteral("The session was disconnected from the remote computer; it is still signed in there.");
    case ERRINFO_IDLE_TIMEOUT: return QStringLiteral("The remote computer disconnected the idle session.");
    case ERRINFO_DISCONNECTED_BY_OTHER_CONNECTION: return QStringLiteral("Another connection took over this session.");
    default: return {};
    }
}
// FreeRDP frees and reloads every channel while connecting, through LoadChannels; a channel
// added any earlier never reaches the server.
BOOL loadChannels(freerdp* instance) {
    auto* context=instance->context;
    if(!freerdp_client_load_addins(context->channels,context->settings)) return FALSE;
    auto* value=owner(context);
    if(value->options.value("settings").toObject().value("file_helper").toBool())
        return freerdp_channels_client_load_ex(context->channels,context->settings,files::entry,value)==0;
    return TRUE;
}
BOOL preConnect(freerdp* instance) {
    auto* context=instance->context;
    if(PubSub_SubscribeChannelConnected(context->pubSub,channelConnected)<0 || PubSub_SubscribeChannelDisconnected(context->pubSub,channelDisconnected)<0) return FALSE;
    return freerdp_client_load_addins(context->channels,context->settings);
}
BOOL postConnect(freerdp* instance) {
    auto* context=instance->context;
    if(!gdi_init(instance,PIXEL_FORMAT_BGRA32)) return FALSE;
    context->update->EndPaint=paint; context->update->DesktopResize=resize;
    owner(context)->status("connected","Remote desktop connected.");
    return paint(context);
}
UINT16 scancode(int key) {
    static const UINT16 letters[]={0x1e,0x30,0x2e,0x20,0x12,0x21,0x22,0x23,0x17,0x24,0x25,0x26,0x32,0x31,0x18,0x19,0x10,0x13,0x1f,0x14,0x16,0x2f,0x11,0x2d,0x15,0x2c};
    if(key>=Qt::Key_A && key<=Qt::Key_Z) return letters[key-Qt::Key_A];
    if(key>=Qt::Key_1 && key<=Qt::Key_9) return UINT16(2+key-Qt::Key_1);
    if(key>=Qt::Key_F1 && key<=Qt::Key_F10) return UINT16(0x3b+key-Qt::Key_F1);
    switch(key) {
    case Qt::Key_0:return 0x0b; case Qt::Key_F11:return 0x57; case Qt::Key_F12:return 0x58;
    case Qt::Key_Escape:return 1; case Qt::Key_Tab:case Qt::Key_Backtab:return 0x0f;
    case Qt::Key_Return:case Qt::Key_Enter:return 0x1c; case Qt::Key_Backspace:return 0x0e;
    case Qt::Key_Minus:return 0x0c;case Qt::Key_Equal:return 0x0d;case Qt::Key_BracketLeft:return 0x1a;case Qt::Key_BracketRight:return 0x1b;
    case Qt::Key_Semicolon:return 0x27;case Qt::Key_Apostrophe:return 0x28;case Qt::Key_QuoteLeft:return 0x29;case Qt::Key_Backslash:return 0x2b;
    case Qt::Key_Comma:return 0x33;case Qt::Key_Period:return 0x34;case Qt::Key_Slash:return 0x35;
    case Qt::Key_Space:return 0x39;case Qt::Key_Shift:return 0x2a;case Qt::Key_Control:return 0x1d;case Qt::Key_Alt:return 0x38;case Qt::Key_Meta:return 0x15b;
    case Qt::Key_Left:return 0x14b;case Qt::Key_Right:return 0x14d;case Qt::Key_Up:return 0x148;case Qt::Key_Down:return 0x150;
    case Qt::Key_Home:return 0x147;case Qt::Key_End:return 0x14f;case Qt::Key_PageUp:return 0x149;case Qt::Key_PageDown:return 0x151;
    case Qt::Key_Insert:return 0x152;case Qt::Key_Delete:return 0x153;case Qt::Key_CapsLock:return 0x3a;
    default:return 0;
    }
}
void sendKey(rdpInput* input,UINT16 code,bool down) {
    freerdp_input_send_keyboard_event(input,UINT16((down?0:KBD_FLAGS_RELEASE)|((code&0x100)?KBD_FLAGS_EXTENDED:0)),UINT16(code&0xff));
}
void processInput(Session* value,rdpContext* context,const QJsonObject& event) {
    const auto op=event.value("op").toString(); auto* input=context->input;
    if(op=="batch") {
        {std::lock_guard<std::mutex> lock(value->mutex);const int wide=event.value("expected_width").toInt(),high=event.value("expected_height").toInt();
            // Input that names no size, a macro's typing, is for the desktop at any size; input aimed
            // at a screenshot names that screenshot's size and is dropped once the desktop has another.
            if(event.value("expected_generation").toDouble()!=double(value->generation) || (wide>0 && (wide!=value->frame.width() || high!=value->frame.height())))return;}
        for(const auto& item:event.value("events").toArray()){if(value->stop)break;processInput(value,context,item.toObject());}return;}
    if(op=="scan"){sendKey(input,UINT16(event.value("code").toInt()),event.value("down").toBool());return;}
    if(op=="text") {
        const auto text=event.value("text").toString();
        bool previousCR=false;
        for(QChar c:text) {
            if(value->stop)break;
            if(c=='\n' && previousCR){previousCR=false;continue;}previousCR=c=='\r';
            if(c=='\r' || c=='\n' || c=='\t'){const UINT16 code=c=='\t'?0xf:0x1c;sendKey(input,code,true);sendKey(input,code,false);}
            else{freerdp_input_send_unicode_keyboard_event(input,0,c.unicode());freerdp_input_send_unicode_keyboard_event(input,KBD_FLAGS_RELEASE,c.unicode());}
        }
    } else if(op=="key") {
        const auto code=scancode(event.value("key").toInt()); const bool down=event.value("down").toBool();
        if(code) { sendKey(input,code,down); if(down) value->pressed.insert(code); else value->pressed.erase(code); }
    } else if(op=="release_all") {
        for(auto code:value->pressed) { sendKey(input,code,false); }
        value->pressed.clear();
        for(UINT16 flag:{PTR_FLAGS_BUTTON1,PTR_FLAGS_BUTTON2,PTR_FLAGS_BUTTON3}) {
            if(value->mouseButtons&flag) freerdp_input_send_mouse_event(input,flag,value->mouseX,value->mouseY);
        }
        value->mouseButtons=0;
    } else if(op=="clipboard") {
        std::lock_guard<std::recursive_mutex> channel(value->channelMutex);
        if(value->clip) advertiseClipboard(value->clip);
    } else {
        UINT16 flags=0;
        if(op=="move") flags=PTR_FLAGS_MOVE;
        else if(op=="button") {
            const int button=event.value("button").toInt();
            flags=button==1?PTR_FLAGS_BUTTON1:button==2?PTR_FLAGS_BUTTON2:button==4?PTR_FLAGS_BUTTON3:0;
            if(event.value("down").toBool()) {value->mouseButtons|=flags;flags|=PTR_FLAGS_DOWN;}
            else value->mouseButtons&=UINT16(~flags);
        } else if(op=="wheel") flags=PTR_FLAGS_WHEEL|UINT16(event.value("delta").toInt()&0x1ff);
        value->mouseX=UINT16(std::clamp(event.value("x").toInt(),0,int(context->gdi->width)-1));
        value->mouseY=UINT16(std::clamp(event.value("y").toInt(),0,int(context->gdi->height)-1));
        if(flags) freerdp_input_send_mouse_event(input,flags,value->mouseX,value->mouseY);
    }
}
void run(Session* value,QString username,QString password) {
    // Only the folder chosen for this session is shared, and only while it is connected.
    const QString shared=value->options.value("settings").toObject().value("shared_folder").toString();
    const QString helper=value->helperFolder;
    if(!helper.isEmpty() && !QFileInfo(helper).isDir()) {
        password.fill(QChar(0));
        value->status("error",QStringLiteral("The file helper's folder %1 is missing.").arg(helper));value->done=true;return;
    }
    if(!shared.isEmpty() && !QFileInfo(shared).isDir()) {
        password.fill(QChar(0));
        value->status("error",QStringLiteral("The shared folder %1 does not exist. Choose another in the session's settings.").arg(shared));value->done=true;return;
    }
    RDP_CLIENT_ENTRY_POINTS entry{}; entry.Version=RDP_CLIENT_INTERFACE_VERSION; entry.Size=sizeof(entry); entry.ContextSize=sizeof(Context);
    entry.ClientNew=[](freerdp*,rdpContext*)->BOOL{return TRUE;};
    auto* context=freerdp_client_context_new(&entry);
    if(!context) { value->status("error","Cannot initialize the FreeRDP library.");value->done=true;return; }
    reinterpret_cast<Context*>(context)->owner=value; auto* instance=context->instance;
    {std::lock_guard<std::mutex> life(value->lifeMutex); value->instance=instance;}
    instance->PreConnect=preConnect;instance->PostConnect=postConnect;instance->LoadChannels=loadChannels;
    instance->VerifyCertificateEx=certificate;instance->VerifyChangedCertificateEx=changedCertificate;
#if FREERDP_VERSION_MINOR >= 25
    instance->AuthenticateEx=authenticateEx;
#else
    instance->Authenticate=authenticate;
#endif
    auto* settings=context->settings; bool configured=true;
    auto setBool=[&](auto key,bool v){configured=freerdp_settings_set_bool(settings,key,v)&&configured;};
    auto setInt=[&](auto key,UINT32 v){configured=freerdp_settings_set_uint32(settings,key,v)&&configured;};
    auto setString=[&](auto key,const QString& v){configured=freerdp_settings_set_string(settings,key,v.toUtf8().constData())&&configured;};
    QString domain=value->options.value("settings").toObject().value("domain").toString();
    if(username.contains('\\')) {domain=username.section('\\',0,0);username=username.section('\\',1);}
    setString(FreeRDP_ServerHostname,value->options.value("host").toString());setInt(FreeRDP_ServerPort,UINT32(value->options.value("port").toInt(3389)));
    // A proxy, reached first; the certificate and sign-in stay the computer's own, by its name. An SSH
    // gateway's SOCKS5 port on this computer, ready only at connecting, comes as the route.
    QJsonObject route;{std::lock_guard<std::mutex> lock(value->mutex);route=value->route;}
    const QJsonObject proxy=route.contains("proxy")?route.value("proxy").toObject():value->options.value("settings").toObject().value("proxy").toObject();
    if(!proxy.isEmpty()) {
        // The session's checks allow SOCKS5 and HTTP only, without a password.
        setInt(FreeRDP_ProxyType,proxy.value("kind").toString()==QLatin1String("socks5")?PROXY_TYPE_SOCKS:PROXY_TYPE_HTTP);
        setString(FreeRDP_ProxyHostname,proxy.value("host").toString());
        configured=freerdp_settings_set_uint16(settings,FreeRDP_ProxyPort,UINT16(proxy.value("port").toInt()))&&configured;
    }
    setString(FreeRDP_Username,username);setString(FreeRDP_Domain,domain);setString(FreeRDP_Password,password);
    password.fill(QChar(0));password.clear();
    QString config=qEnvironmentVariable("LINXTERM_DATA_DIR");
#ifdef Q_OS_MACOS
    const auto place=QStandardPaths::GenericDataLocation; // ~/Library/Application Support, with LinXTerm's other files.
#else
    const auto place=QStandardPaths::GenericConfigLocation;
#endif
    if(config.isEmpty()) config=QStandardPaths::writableLocation(place)+"/LinXTerm";
    config+="/rdp"; QDir().mkpath(config); setString(FreeRDP_ConfigPath,config);
    // The tab's size, or with no dynamic resolution the fixed size chosen, else the tab's when connecting.
    QSize initial(1280,720);
    {std::lock_guard<std::mutex> lock(value->mutex);initial=value->dynamic?value->requestedSize:value->fixedSize.isValid()?value->fixedSize:value->tabSize;}
    {std::lock_guard<std::mutex> lock(value->mutex);value->chooseScale();
        setInt(FreeRDP_DesktopScaleFactor,UINT32(value->desktopScale));setInt(FreeRDP_DeviceScaleFactor,UINT32(value->deviceScale));
        if(value->keyboardLayout) setInt(FreeRDP_KeyboardLayout,value->keyboardLayout);}
    setInt(FreeRDP_DesktopWidth,UINT32(initial.width()));setInt(FreeRDP_DesktopHeight,UINT32(initial.height()));setInt(FreeRDP_TcpConnectTimeout,5000);
    // Colour depth, the console session, a start program, the desktop experience and a
    // Remote Desktop Gateway signed in to with the session's account.
    const auto more=value->options.value("settings").toObject().value("options").toObject();
    setInt(FreeRDP_ColorDepth,UINT32(more.value("colour_depth").toInt(32)));
    setBool(FreeRDP_ConsoleSession,more.value("admin_console").toBool());
    if(!more.value("start_program").toString().isEmpty()) {
        setString(FreeRDP_AlternateShell,more.value("start_program").toString());
        if(!more.value("start_folder").toString().isEmpty()) setString(FreeRDP_ShellWorkingDirectory,more.value("start_folder").toString());
    }
    const UINT32 experience=UINT32(value->options.value("performance_flags").toInt(0x80));
    setBool(FreeRDP_DisableWallpaper,experience&0x1);setBool(FreeRDP_DisableFullWindowDrag,experience&0x2);
    setBool(FreeRDP_DisableMenuAnims,experience&0x4);setBool(FreeRDP_DisableThemes,experience&0x8);
    setBool(FreeRDP_AllowFontSmoothing,experience&0x80);setBool(FreeRDP_AllowDesktopComposition,experience&0x100);
    freerdp_performance_flags_make(settings);
    const QString gateway=value->options.value("rd_gateway_host").toString();
    if(!gateway.isEmpty()) {
        setBool(FreeRDP_GatewayEnabled,true);setString(FreeRDP_GatewayHostname,gateway);
        setInt(FreeRDP_GatewayPort,UINT32(value->options.value("rd_gateway_port").toInt(443)));
        setInt(FreeRDP_GatewayUsageMethod,TSC_PROXY_MODE_DIRECT);setBool(FreeRDP_GatewayUseSameCredentials,true);
        setBool(FreeRDP_GatewayRpcTransport,true);setBool(FreeRDP_GatewayHttpTransport,true);
    }
    setBool(FreeRDP_SoftwareGdi,true);setBool(FreeRDP_TlsSecurity,true);setBool(FreeRDP_NlaSecurity,true);setBool(FreeRDP_RdpSecurity,false);
    setBool(FreeRDP_IgnoreCertificate,false);setBool(FreeRDP_AutoAcceptCertificate,false);setBool(FreeRDP_AutoDenyCertificate,false);
    setBool(FreeRDP_RedirectClipboard,value->clipboardEnabled);setBool(FreeRDP_SupportDisplayControl,value->dynamic);
    setBool(FreeRDP_DynamicResolutionUpdate,value->dynamic);setBool(FreeRDP_SupportDynamicChannels,true);
    // Devices the session chose; every drive and the serial ports only when chosen.
    const auto devices=value->options.value("settings").toObject().value("devices").toObject();
    const QString audio=devices.value("audio").toString(QStringLiteral("local"));
    const bool printers=devices.value("printers").toBool(false), cards=devices.value("smart_cards").toBool(false);
    const bool ports=devices.value("ports").toBool(false), drives=devices.value("drives").toBool(false);
    setBool(FreeRDP_RedirectDrives,false);setBool(FreeRDP_RedirectPrinters,printers);setBool(FreeRDP_RedirectSmartCards,cards);setBool(FreeRDP_RedirectSerialPorts,ports);
    if(drives) {
        // This computer's file system, as FreeRDP's own clients share every drive.
        const char* every[]={"drive","Computer","*"};
        setBool(FreeRDP_DeviceRedirection,true);
        configured=freerdp_client_add_device_channel(settings,3,every) && configured;
    }
    if(ports) {
        // Each serial port this computer really has, as COM1, COM2 and on.
        setBool(FreeRDP_DeviceRedirection,true);
        int number=0;
        const auto found=QDir(QStringLiteral("/sys/class/tty")).entryList({QStringLiteral("ttyS*"),QStringLiteral("ttyUSB*"),QStringLiteral("ttyACM*")},QDir::Dirs|QDir::System,QDir::Name);
        for(const auto& name:found) {
            // A ttyS port the kernel lists without a chip behind it has type 0.
            QFile type(QStringLiteral("/sys/class/tty/%1/type").arg(name));
            if(!QFileInfo::exists(QStringLiteral("/sys/class/tty/%1/device").arg(name)) || (name.startsWith(QLatin1String("ttyS")) && (!type.open(QIODevice::ReadOnly) || type.readAll().trimmed()=="0"))) continue;
            const QByteArray com=QStringLiteral("COM%1").arg(++number).toUtf8(), path=QStringLiteral("/dev/%1").arg(name).toUtf8();
            const char* serial[]={"serial",com.constData(),path.constData()};
            configured=freerdp_client_add_device_channel(settings,3,serial) && configured;
        }
    }
    setBool(FreeRDP_AudioPlayback,audio==QLatin1String("local"));setBool(FreeRDP_RemoteConsoleAudio,audio==QLatin1String("remote"));
    setBool(FreeRDP_AudioCapture,devices.value("microphone").toBool(false));
    if(printers||cards) setBool(FreeRDP_DeviceRedirection,true);
    if(!shared.isEmpty()) {
        const QByteArray path=QDir::cleanPath(shared).toUtf8();
        const char* drive[]={"drive","LinXTerm",path.constData()};
        setBool(FreeRDP_DeviceRedirection,true);
        configured=freerdp_client_add_device_channel(settings,3,drive) && configured;
    }
    if(!helper.isEmpty()) {
        const QByteArray path=QDir::cleanPath(helper).toUtf8();
        const char* drive[]={"drive","LXTHelper",path.constData()};
        setBool(FreeRDP_DeviceRedirection,true);
        configured=freerdp_client_add_device_channel(settings,3,drive) && configured;
    }
    // Windows publishes display-control capabilities with its graphics pipeline.
    // FreeRDP's software GDI renderer handles both this and older bitmap servers.
    setBool(FreeRDP_SupportGraphicsPipeline,true);setBool(FreeRDP_GfxH264,false);
    const bool connected=configured && !value->stop && freerdp_connect(instance);
    auto lastResize=std::chrono::steady_clock::time_point{};
    while(connected && !value->stop && !freerdp_shall_disconnect_context(context)) {
        std::deque<QJsonObject> events; QSize wanted;bool needsResize=false;std::vector<QRect> layout;
        const auto now=std::chrono::steady_clock::now();
        {std::lock_guard<std::mutex> lock(value->mutex); events.swap(value->input);wanted=value->requestedSize;layout=value->monitors;
            needsResize=value->visible && value->resizeReady && value->targetAttempts<RDP_RESIZE_TRIES && value->frame.size()!=wanted && now-value->sizeChanged>=std::chrono::milliseconds(250) && now-lastResize>=std::chrono::milliseconds(std::max(1000,rdp_resize_wait_ms(value->targetAttempts)));}
        for(const auto& event:events) processInput(value,context,event);
        // The whole picture asked for again: output allowed (in case the server thinks it was suppressed)
        // and every pixel refreshed. Asked once per input that brought no new frame in 1.5 seconds.
        bool refresh=value->refreshWanted.exchange(false);
        {std::lock_guard<std::mutex> lock(value->mutex);
            if(!events.empty() && !value->inputWatch){value->inputWatch=true;value->lastInput=now;value->serialAtInput=value->serial;}
            if(value->inputWatch && value->serial!=value->serialAtInput)value->inputWatch=false;
            else if(value->inputWatch && now-value->lastInput>=std::chrono::milliseconds(1500)){value->inputWatch=false;refresh=true;}
        }
        if(refresh && context->gdi && context->gdi->width>0 && context->gdi->height>0) {
            const RECTANGLE_16 area{0,0,UINT16(std::min<INT32>(context->gdi->width,65535)-1),UINT16(std::min<INT32>(context->gdi->height,65535)-1)};
            if(context->update->SuppressOutput)context->update->SuppressOutput(context,1,&area);
            if(context->update->RefreshRect)context->update->RefreshRect(context,1,&area);
            std::lock_guard<std::mutex> lock(value->mutex);++value->refreshes;
        }
        {
        std::lock_guard<std::recursive_mutex> channel(value->channelMutex);
        if(value->display && value->dynamic && needsResize) {
            // One monitor the tab's size, or one for each screen of this computer, laid out as they are.
            if(layout.empty()) layout.push_back(QRect(QPoint(0,0),wanted));
            std::vector<DISPLAY_CONTROL_MONITOR_LAYOUT> monitors(layout.size());
            for(size_t i=0;i<layout.size();i++) {
                auto& monitor=monitors[i];const auto& place=layout[i];
                monitor.Flags=place.topLeft()==QPoint(0,0)?DISPLAY_CONTROL_MONITOR_PRIMARY:0;
                monitor.Left=INT32(place.x());monitor.Top=INT32(place.y());
                monitor.Width=UINT32(place.width());monitor.Height=UINT32(place.height());monitor.PhysicalWidth=UINT32(rdp_physical_mm(place.width()));monitor.PhysicalHeight=UINT32(rdp_physical_mm(place.height()));
                monitor.DesktopScaleFactor=UINT32(value->desktopScale);monitor.DeviceScaleFactor=UINT32(value->deviceScale);
            }
            const auto status=value->display->SendMonitorLayout(value->display,UINT32(monitors.size()),monitors.data());lastResize=now;
            std::lock_guard<std::mutex> lock(value->mutex);value->resizeError=status;++value->resizeAttempts;++value->targetAttempts;
            if(!status) value->sentMonitors=int(monitors.size());
        }
        }
        HANDLE handles[MAXIMUM_WAIT_OBJECTS];const DWORD count=freerdp_get_event_handles(context,handles,MAXIMUM_WAIT_OBJECTS);
        if(!count) break;
        const DWORD wait=WaitForMultipleObjects(count,handles,FALSE,30);
        // As FreeRDP's own clients do: also after a timeout, so queued channel writes are sent.
        if(wait==WAIT_FAILED || !freerdp_check_event_handles(context)) break;
    }
    const UINT32 error=freerdp_get_last_error(context);
    const QString there=value->stop ? QString() : ended_there(freerdp_error_info(instance));
    QString message=value->stop ? "Disconnected." : !there.isEmpty() ? there : QStringLiteral("RDP ended: %1 (0x%2).").arg(QString::fromUtf8(freerdp_get_last_error_string(error))).arg(error,8,16,QChar('0'));
    {std::lock_guard<std::mutex> lock(value->mutex);if(value->refusedCertificate && !value->stop) message=QStringLiteral("The computer's certificate could not be checked, and this session is set not to connect then.");}
    freerdp_disconnect(instance);
    if(context->gdi) gdi_free(instance);
    {std::lock_guard<std::mutex> life(value->lifeMutex); value->instance=nullptr; freerdp_client_context_free(context);}
    {std::lock_guard<std::mutex> lock(value->mutex);value->state=value->stop?"disconnected":"error";value->message=message;value->certificate={};value->clipboardReady=false;value->resizeReady=false;value->authenticationFailed=error==FREERDP_ERROR_AUTHENTICATION_FAILED;value->endedThere=!there.isEmpty();}
    value->done=true;
}
class ImageProvider final:public QQuickImageProvider {
public:
    ImageProvider():QQuickImageProvider(QQuickImageProvider::Image) {}
    QImage requestImage(const QString& name,QSize* size,const QSize&) override {
        auto value=lookup(name.section('/',0,0)); if(!value) return {};
        std::lock_guard<std::mutex> lock(value->mutex);if(size) *size=value->frame.size();return value->frame;
    }
};
}

void initialize_rdp_images(QQmlApplicationEngine& engine) {
    engine.addImageProvider(QStringLiteral("rdp"),new linxterm_linux_rdp::ImageProvider());
    QObject::connect(QCoreApplication::instance(),&QCoreApplication::aboutToQuit,QCoreApplication::instance(),[]{linxterm_linux_rdp::closeAll();});
}
QString linux_rdp_action(const QString& command,const QString& payload,const QString& password) {
    using namespace linxterm_linux_rdp;
    const auto options=QJsonDocument::fromJson(payload.toUtf8()).object();const auto id=options.value("id").toString();QJsonObject result;
    reap();
    if(command=="close_all") {closeAll();result["ok"]=true;}
    else if(command=="close") {close(id);result["ok"]=true;}
    else if(command=="create") {
        std::lock_guard<std::mutex> lock(registryMutex);
        if(sessions.size()+retired.size()>=8 || id.isEmpty()) {result["ok"]=false;result["error"]="Close an RDP tab before opening another (limit: eight).";}
        else {sessions[id]=std::make_shared<Session>(options);result["ok"]=true;}
    } else if(auto value=lookup(id)) {
        QString error;
        if(command=="connect") {
            if(!value->done) error="Disconnect this RDP connection before reconnecting.";
            else {
                if(value->worker.joinable()) value->worker.join();
                {std::lock_guard<std::mutex> lock(value->mutex);value->state="connecting";value->message="Connecting...";value->certificate={};value->frame={};value->serial=0;++value->generation;value->input.clear();value->pressed.clear();value->clip=nullptr;value->display=nullptr;value->trustPending=false;value->authRequests=0;value->authenticationFailed=false;value->endedThere=false;value->resizeReady=false;value->clipboardReady=false;value->resizeError=CHANNEL_RC_OK;value->resizeAttempts=0;value->targetAttempts=0;}
                value->stop=false;value->done=false;value->helperFolder=options.value("helper_folder").toString();
                {std::lock_guard<std::mutex> lock(value->mutex);value->route=options.value("route").toObject();value->refusedCertificate=false;}
                value->worker=std::thread(run,value.get(),options.value("username").toString(),password);
            }
        } else if(command=="disconnect") {value->cancel();}
        else if(command=="screens") {
            std::lock_guard<std::mutex> lock(value->mutex);
            const auto later=std::chrono::steady_clock::now()-std::chrono::seconds(1);
            if(!options.value("all").toBool()) {
                if(value->allScreens) {value->allScreens=false;value->monitors.clear();value->monitorScreens.clear();value->requestedSize=value->tabSize;value->sizeChanged=later;value->targetAttempts=0;value->resizeError=CHANNEL_RC_OK;}
            } else if(value->state!="connected") error="Connect the remote desktop first.";
            else if(!value->dynamic || !value->resizeReady) error="The remote computer takes no new screen layout here: the session needs dynamic resolution, and the computer display control.";
            else {
                // Each screen as Qt places it, in device pixels, from the screens' top left.
                std::vector<QRect> places;std::vector<int> screens;
                for(const auto& item:options.value("screens").toArray()) {
                    const auto s=item.toObject();
                    // Widths are even, as the remote computer takes them.
                    const QRect place(s.value("x").toInt(),s.value("y").toInt(),s.value("width").toInt()&~1,s.value("height").toInt());
                    if(place.width()<200 || place.height()<200 || place.width()>MaxWidth || place.height()>MaxHeight) {error="A screen of this computer is too small or too large for a remote monitor.";break;}
                    places.push_back(place);screens.push_back(s.value("screen").toInt());
                }
                QRect bounds;for(const auto& p:places) bounds=bounds.united(p);
                for(auto& p:places) p.translate(-bounds.topLeft());
                if(error.isEmpty() && (places.size()<2 || int(places.size())>MostMonitors)) error="This computer has one screen.";
                else if(error.isEmpty() && (bounds.width()>MaxWidth || bounds.height()>MaxHeight)) error="This computer's screens together are larger than LinXTerm draws a remote desktop.";
                else if(error.isEmpty() && std::none_of(places.begin(),places.end(),[](const QRect& p){return p.topLeft()==QPoint(0,0);}))
                    error="No screen is at the top left of the others, where the remote computer's main screen must be.";
                if(error.isEmpty()) {value->monitors=places;value->monitorScreens=screens;value->allScreens=true;value->requestedSize=bounds.size();value->sizeChanged=later;value->targetAttempts=0;value->resizeError=CHANNEL_RC_OK;}
            }
        }
        else if(command=="agent_resize") {
            std::lock_guard<std::mutex> lock(value->mutex);
            if(value->allScreens) error="The desktop is on every screen of this computer, which sets its size.";
            const int asked=options.value("width").toInt(),high=options.value("height").toInt();
            value->agentSize=asked>0 && high>0?QSize(asked,high):QSize();
            value->targetAttempts=0;
        }
        else if(command=="trust") {
            std::lock_guard<std::mutex> lock(value->mutex);
            if(!value->trustPending || options.value("request_id").toDouble()!=double(value->trustToken)) error="This certificate request is no longer active.";
            else {value->trustAccept=options.value("accept").toBool();value->trustRemember=value->trustAccept && options.value("remember").toBool();value->trustPending=false;value->state="connecting";value->message="Checking the connection...";value->trustReady.notify_all();}
        } else if(command=="fit") {std::lock_guard<std::mutex> lock(value->mutex);value->fit=options.value("fit").toBool(true);}
        else if(command=="refresh") {value->refreshWanted=true;}
        else if(command=="agent_capture") {
            QImage frame;{std::lock_guard<std::mutex> lock(value->mutex);if(value->state=="connected" && value->visible)frame=value->frame;}
            result=rdp_agent_image(frame,options);result["frame_width"]=frame.width();result["frame_height"]=frame.height();if(!result.value("ok").toBool())error=result.value("error").toString();
        }else if(command=="agent_input") {
            std::lock_guard<std::mutex> lock(value->mutex);
            if(value->state!="connected" || !value->visible || options.value("expected_generation").toDouble()!=double(value->generation) || (options.value("expected_width").toInt()>0 && (options.value("expected_width").toInt()!=value->frame.width() || options.value("expected_height").toInt()!=value->frame.height())))error="The remote desktop connection/display changed or is unavailable. Capture again.";
            else if(value->input.size()>=MaxInput)error="Remote input is busy; try again.";
            else if(!options.value("validate_only").toBool())value->input.push_back(QJsonObject{{"op","batch"},{"events",options.value("events")},{"expected_generation",options.value("expected_generation")},{"expected_width",options.value("expected_width")},{"expected_height",options.value("expected_height")}});
        }else if(command=="input") {
            std::lock_guard<std::mutex> lock(value->mutex);const auto op=options.value("op").toString();
            if(value->state!="connected") error="The remote desktop is not connected.";
            // Held keys and buttons are let go after what is still waiting to be sent, not instead of
            // it: clearing the queue here lost a character of a macro's or an agent's text now and then.
            else if(op=="release_all") { if(value->input.empty() || value->input.back().value("op")!="release_all")value->input.push_back(options); }
            else if(value->input.size()>=MaxInput || options.value("text").toString().size()>4096) error="Remote input is busy; try again.";
            else if(!QStringList{"key","text","move","button","wheel","release_all"}.contains(op)) error="Unsupported remote input.";
            else {
                if(op=="move" && !value->input.empty() && value->input.back().value("op")=="move") value->input.back()=options;
                else value->input.push_back(options);
            }
        } else if(command=="viewport") {
            const bool active=options.value("visible").toBool();QString remote;bool received=false;
            {std::lock_guard<std::mutex> lock(value->mutex);
                if(value->visible && !active) value->input.push_back(QJsonObject{{"op","release_all"}});
                value->visible=active;
                const double ratio=std::clamp(options.value("scale").toDouble(1),1.0,4.0);
                value->displayScale=qRound(ratio*4)*25;
                auto wanted=rdp_display_size(options.value("width").toDouble(1280),options.value("height").toDouble(720),ratio);
                // An agent's size holds until it asks to follow the tab again, and never exceeds the tab.
                if(value->agentSize.isValid())wanted=rdp_display_size(qMin(value->agentSize.width(),wanted.width()),qMin(value->agentSize.height(),wanted.height()),1);
                if(!options.value("hold_size").toBool()) value->tabSize=wanted;
                // On every screen, the screens set the size.
                if(value->allScreens) wanted=value->requestedSize;
                // While a macro plays on the tab, its bar above the desktop takes a little room: the
                // desktop keeps its size meanwhile, and the picture is fitted.
                if(active && !options.value("hold_size").toBool() && wanted!=value->requestedSize) {value->requestedSize=wanted;value->sizeChanged=std::chrono::steady_clock::now();value->targetAttempts=0;value->resizeError=CHANNEL_RC_OK;}
                if(active && options.value("clipboard_active").toBool() && value->clipboardEnabled && value->remoteClipboardPending) {remote=value->remoteClipboard;received=true;value->remoteClipboardPending=false;value->localClipboard=remote;}
            }
            if(active && options.value("clipboard_active").toBool() && value->clipboardEnabled) {
                auto* clipboard=QGuiApplication::clipboard();if(received) clipboard->setText(remote);
                const QString local=clipboard->text();std::lock_guard<std::mutex> lock(value->mutex);
                if(local.size()<=MaxText && local!=value->localClipboard && value->clipboardReady && value->input.size()<MaxInput) {value->localClipboard=local;value->input.push_back(QJsonObject{{"op","clipboard"}});}
            }
        }
        {std::lock_guard<std::mutex> lock(value->mutex);
            result["ok"]=error.isEmpty();result["error"]=error;result["state"]=value->state;result["message"]=value->message;result["file_helper"]=value->options.value("settings").toObject().value("file_helper").toBool();
            result["authentication_failed"]=value->authenticationFailed;result["ended_there"]=value->endedThere;
            result["embedded"]=true;result["visible"]=value->visible;result["fit"]=value->fit;if(!result.contains("frame_width")){result["frame_width"]=value->frame.width();result["frame_height"]=value->frame.height();}
            if(!result.contains("surface_width")){result["surface_width"]=value->frame.width();result["surface_height"]=value->frame.height();}
            result["frame_serial"]=double(value->serial);result["generation"]=double(value->generation);result["certificate"]=value->certificate;
            result["frame_has_content"]=value->frameContent;
            result["refreshes"]=double(value->refreshes);result["frame_age_ms"]=double(std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now()-value->lastFrame).count());
            result["clipboard_supported"]=value->clipboardReady;result["resize_supported"]=value->resizeReady;result["backend"]="FreeRDP 3 / Qt framebuffer";
            result["dynamic_resolution"]=value->dynamic;result["desktop_scale"]=value->desktopScale;result["device_scale"]=value->deviceScale;result["keyboard_layout"]=value->keyboardLayout?QString::asprintf("%08X",value->keyboardLayout):QString();result["target_width"]=value->requestedSize.width();result["target_height"]=value->requestedSize.height();
            result["all_screens"]=value->allScreens;result["screens"]=int(QGuiApplication::screens().size());result["multi_screen"]=value->dynamic && value->resizeReady;
            result["remote_monitors"]=value->allScreens && value->frame.size()==value->requestedSize?value->sentMonitors:1;
            // Asked every time and never followed: the remote computer keeps a size of its own.
            result["keeps_size"]=value->dynamic && value->state=="connected" && !value->frame.isNull() && value->frame.size()!=value->requestedSize && value->targetAttempts>=RDP_RESIZE_TRIES;
            result["whole_width"]=value->allScreens?value->requestedSize.width():0;result["whole_height"]=value->allScreens?value->requestedSize.height():0;
            QJsonArray monitors;for(size_t i=0;i<value->monitors.size();i++){const auto& p=value->monitors[i];monitors.append(QJsonObject{{"left",p.x()},{"top",p.y()},{"width",p.width()},{"height",p.height()},{"screen",value->monitorScreens[i]}});}
            result["monitors"]=monitors;
            result["resize_attempts"]=value->resizeAttempts;result["resize_error"]=value->resizeError ? QStringLiteral("Display update error %1").arg(value->resizeError) : QString();
            result["resize_state"]=!value->dynamic ? "fixed" : value->frame.size()==value->requestedSize ? "matched" : value->resizeError ? "failed" : !value->resizeReady ? "waiting_for_server" : value->targetAttempts>=RDP_RESIZE_TRIES ? "server_kept_resolution" : "pending";
        }
    } else {result["ok"]=false;result["error"]="RDP tab is no longer open.";}
    return QString::fromUtf8(QJsonDocument(result).toJson(QJsonDocument::Compact));
}
#endif
