// The file helper's static virtual channel for the Microsoft RDP control. The control loads this
// program's own VirtualChannelEntry through PluginDlls, once for each connection of a tab whose
// file panel is on; connections claim the tabs that asked, in the order they asked.
#include <windows.h>
#include <cchannel.h>
#include <algorithm>
#include <cstring>
#include <deque>
#include <map>
#include <mutex>
#include <string>
#include <vector>

extern "C" void linxterm_rdp_channel_event(const char* tab, int kind, const unsigned char* data, size_t length);

namespace {
constexpr int Opened = 1, Data = 2, Sent = 3, Closed = 4;
constexpr char Name[] = "LXTFILE";
struct Channel {
    LPVOID init = nullptr;
    DWORD open = 0;
    bool opened = false;
};
std::mutex lock;
CHANNEL_ENTRY_POINTS points{};
std::deque<std::string> expected;
std::map<LPVOID, std::string> byInit;
std::map<DWORD, std::string> byOpen;
std::map<std::string, Channel> byTab;

std::string tabOfOpen(DWORD open) {
    std::lock_guard<std::mutex> guard(lock);
    const auto found = byOpen.find(open);
    return found == byOpen.end() ? std::string() : found->second;
}

VOID VCAPITYPE openEvent(DWORD open, UINT event, LPVOID data, UINT32 length, UINT32, UINT32) {
    const auto tab = tabOfOpen(open);
    if (event == CHANNEL_EVENT_DATA_RECEIVED) {
        if (!tab.empty()) linxterm_rdp_channel_event(tab.c_str(), Data, static_cast<const unsigned char*>(data), length);
    } else if (event == CHANNEL_EVENT_WRITE_COMPLETE || event == CHANNEL_EVENT_WRITE_CANCELLED) {
        // The data pointer is the buffer handed to VirtualChannelWrite, now ours to free.
        auto* buffer = static_cast<std::vector<unsigned char>*>(data);
        const auto size = buffer ? buffer->size() : 0;
        delete buffer;
        if (!tab.empty()) linxterm_rdp_channel_event(tab.c_str(), Sent, nullptr, size);
    }
}

VOID VCAPITYPE initEvent(LPVOID init, UINT event, LPVOID, UINT) {
    std::string tab;
    {
        std::lock_guard<std::mutex> guard(lock);
        const auto found = byInit.find(init);
        if (found == byInit.end()) return;
        tab = found->second;
    }
    if (event == CHANNEL_EVENT_CONNECTED) {
        DWORD open = 0;
        char name[sizeof(Name)];
        std::memcpy(name, Name, sizeof(Name));
        if (points.pVirtualChannelOpen(init, &open, name, openEvent) != CHANNEL_RC_OK) return;
        {
            std::lock_guard<std::mutex> guard(lock);
            byOpen[open] = tab;
            byTab[tab] = Channel{init, open, true};
        }
        linxterm_rdp_channel_event(tab.c_str(), Opened, nullptr, 0);
    } else if (event == CHANNEL_EVENT_DISCONNECTED || event == CHANNEL_EVENT_TERMINATED) {
        bool known = false;
        {
            std::lock_guard<std::mutex> guard(lock);
            const auto found = byTab.find(tab);
            if (found != byTab.end() && found->second.init == init) {
                byOpen.erase(found->second.open);
                byTab.erase(found);
                known = true;
            }
            if (event == CHANNEL_EVENT_TERMINATED) byInit.erase(init);
        }
        if (known) linxterm_rdp_channel_event(tab.c_str(), Closed, nullptr, 0);
    }
}
}  // namespace

// A connection that did not start, or ended before it asked, does not claim the channel: the next
// one, another tab's perhaps, would otherwise be given this tab's name.
extern "C" void linxterm_rdp_channel_forget(const char* tab) {
    std::lock_guard<std::mutex> guard(lock);
    expected.erase(std::remove(expected.begin(), expected.end(), std::string(tab)), expected.end());
}

// The next connection of this tab registers the channel.
extern "C" void linxterm_rdp_channel_expect(const char* tab) {
    linxterm_rdp_channel_forget(tab);
    std::lock_guard<std::mutex> guard(lock);
    expected.emplace_back(tab);
}

extern "C" int linxterm_rdp_channel_write(const char* tab, const unsigned char* data, size_t length) {
    DWORD open = 0;
    {
        std::lock_guard<std::mutex> guard(lock);
        const auto found = byTab.find(tab);
        if (found == byTab.end() || !found->second.opened) return 1;
        open = found->second.open;
    }
    auto* buffer = new std::vector<unsigned char>(data, data + length);
    const auto result = points.pVirtualChannelWrite(open, buffer->data(), ULONG(buffer->size()), buffer);
    if (result != CHANNEL_RC_OK) { delete buffer; return int(result); }
    return 0;
}

extern "C" __declspec(dllexport) BOOL VCAPITYPE VirtualChannelEntry(PCHANNEL_ENTRY_POINTS entry) {
    if (!entry || entry->cbSize < sizeof(CHANNEL_ENTRY_POINTS)) return FALSE;
    std::string tab;
    {
        std::lock_guard<std::mutex> guard(lock);
        if (expected.empty()) return FALSE;
        tab = expected.front();
        expected.pop_front();
        points = *entry;
    }
    CHANNEL_DEF definition{};
    std::memcpy(definition.name, Name, sizeof(Name));
    definition.options = CHANNEL_OPTION_INITIALIZED | CHANNEL_OPTION_ENCRYPT_RDP;
    LPVOID init = nullptr;
    if (entry->pVirtualChannelInit(&init, &definition, 1, VIRTUAL_CHANNEL_VERSION_WIN2000, initEvent) != CHANNEL_RC_OK) return FALSE;
    std::lock_guard<std::mutex> guard(lock);
    byInit[init] = tab;
    return TRUE;
}
