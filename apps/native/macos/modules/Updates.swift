import Foundation
import Sparkle

/// The app's updates: Sparkle checks, downloads, verifies and installs; what the person sees is the pill in the launcher's search field
/// (update-pill.contract), so none of Sparkle's windows open. `data/src/updates.rs` starts it in an Official Build only.
private final class Updater: NSObject, SPUUserDriver, SPUUpdaterDelegate {
    /// One per process: each window's session makes its own module.
    static let shared = Updater()
    static let topic = "updates"

    enum Stage: String {
        case idle, checking, note, available, installing, ready, failed
    }

    private(set) var stage = Stage.idle
    private var version = ""
    private var message = ""
    /// Of the download, in whole percent; -1 while there is no telling.
    private var percent = -1
    private var updater: SPUUpdater?
    private var listeners = NSHashTable<Listener>.weakObjects()
    /// What Sparkle waits for: an answer to "install?", or a way to stop.
    private var answer: ((SPUUserUpdateChoice) -> Void)?
    private var cancellation: (() -> Void)?
    private var expected: UInt64 = 0
    private var received: UInt64 = 0
    /// The person already said yes, so the check that is running goes on to the download by itself.
    private var wanted = false
    private var notes = 0

    private static let installedKey = "DashflowInstalledUpdate"
    private static var running: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
    }

    final class Listener: NSObject {
        let changed: () -> Void
        init(_ changed: @escaping () -> Void) { self.changed = changed }
    }

    func listen(_ listener: Listener) { listeners.add(listener) }

    /// Without a feed in Info.plist there is nothing to ask, so nothing starts.
    func start() {
        guard updater == nil, Bundle.main.object(forInfoDictionaryKey: "SUFeedURL") != nil else { return }
        let updater = SPUUpdater(hostBundle: .main, applicationBundle: .main, userDriver: self, delegate: self)
        do { try updater.start() } catch {
            NSLog("Updates are off: %@", error.localizedDescription)
            return
        }
        self.updater = updater
        // The version that was put in place before this launch, told once.
        let defaults = UserDefaults.standard
        if let installed = defaults.string(forKey: Self.installedKey) {
            defaults.removeObject(forKey: Self.installedKey)
            if installed == Self.running { note("Updated to \(installed)") }
        }
    }

    var state: [String: Any] {
        [
            "stage": updater == nil ? "off" : stage.rawValue, "version": version, "message": message, "percent": percent,
            "running": Self.running, "automatic": updater?.automaticallyChecksForUpdates ?? false,
        ]
    }

    func act(_ action: String) {
        guard let updater else { return }
        switch action {
        case "check":
            guard stage == .idle || stage == .note || stage == .failed else { return }
            show(.checking, message: "Checking…")
            updater.checkForUpdates()
        case "install": install(updater)
        case "dismiss": dismiss()
        case "relaunch":
            guard stage == .ready, let answer else { return }
            self.answer = nil
            UserDefaults.standard.set(version, forKey: Self.installedKey)
            answer(.install)
        case "automatic", "manual":
            updater.automaticallyChecksForUpdates = action == "automatic"
            changed()
        default: break
        }
    }

    private func install(_ updater: SPUUpdater) {
        guard stage == .available || stage == .failed else { return }
        // It was the question itself that failed: ask again, and offer what comes of it.
        guard !version.isEmpty else { return act("check") }
        wanted = true
        percent = -1
        show(.installing, message: "Downloading…")
        if let answer {
            self.answer = nil
            answer(.install)
        } else {
            updater.checkForUpdates()
        }
    }

    private func dismiss() {
        switch stage {
        case .installing:
            wanted = false
            cancellation?()
            cancellation = nil
            // Still on offer, as before the click.
            show(.available)
        case .available, .ready:
            let answer = answer
            self.answer = nil
            show(.idle)
            // An update that is ready is put in place once Dashflow quits.
            answer?(.dismiss)
        case .note, .failed: show(.idle)
        case .checking:
            cancellation?()
            cancellation = nil
            show(.idle)
        case .idle: break
        }
    }

    private func show(_ stage: Stage, message: String = "") {
        self.stage = stage
        self.message = message
        changed()
    }

    private func changed() { for listener in listeners.allObjects { listener.changed() } }

    /// Something to know, gone by itself.
    private func note(_ text: String) {
        notes += 1
        let mine = notes
        show(.note, message: text)
        DispatchQueue.main.asyncAfter(deadline: .now() + 6) { [weak self] in
            guard let self, self.notes == mine, self.stage == .note else { return }
            self.show(.idle)
        }
    }

    // MARK: - SPUUserDriver

    func show(_ request: SPUUpdatePermissionRequest, reply: @escaping (SUUpdatePermissionResponse) -> Void) {
        reply(SUUpdatePermissionResponse(automaticUpdateChecks: true, sendSystemProfile: false))
    }

    func showUserInitiatedUpdateCheck(cancellation: @escaping () -> Void) { self.cancellation = cancellation }

    func showUpdateFound(
        with item: SUAppcastItem, state: SPUUserUpdateState, reply: @escaping (SPUUserUpdateChoice) -> Void
    ) {
        cancellation = nil
        version = item.displayVersionString
        if wanted {
            reply(.install)
        } else {
            answer = reply
            show(.available)
        }
    }

    func showUpdateNotFoundWithError(_ error: any Error, acknowledgement: @escaping () -> Void) {
        cancellation = nil
        wanted = false
        note("Up to date")
        acknowledgement()
    }

    func showUpdaterError(_ error: any Error, acknowledgement: @escaping () -> Void) {
        cancellation = nil
        wanted = false
        // A cancelled download is no failure. One that failed keeps its version, for Try Again.
        if stage == .checking || stage == .installing {
            show(.failed, message: Self.reason(error))
        }
        acknowledgement()
    }

    /// In the app's own words where a person can do something about it; Sparkle's for the rest.
    private static func reason(_ error: any Error) -> String {
        let error = error as NSError
        // A refused file arrives as a failed installation; what was wrong with it lies underneath.
        let codes = sequence(first: error) { $0.userInfo[NSUnderlyingErrorKey] as? NSError }
            .filter { $0.domain == SUSparkleErrorDomain }.compactMap { SUError(rawValue: OSStatus($0.code)) }
        let refused: [SUError] = [.unarchivingError, .signatureError, .validationError]
        guard let code = codes.first(where: refused.contains) ?? codes.first else { return error.localizedDescription }
        switch code {
        case .appcastError, .appcastParseError, .resumeAppcastError:
            return "Dashflow could not ask for updates. Check your internet connection."
        case .downloadError, .temporaryDirectoryError:
            return "The download did not finish. Check your internet connection."
        case .unarchivingError, .signatureError, .validationError:
            return "The downloaded file is damaged or not from Dashflow, so it was not installed."
        case .installationWriteNoPermissionError:
            return "Dashflow may not be replaced where it is. Move it to your Applications folder."
        default: return error.localizedDescription
        }
    }

    func showDownloadInitiated(cancellation: @escaping () -> Void) {
        self.cancellation = cancellation
        (expected, received) = (0, 0)
    }

    func showDownloadDidReceiveExpectedContentLength(_ length: UInt64) { expected = length }

    func showDownloadDidReceiveData(ofLength length: UInt64) {
        received += length
        guard expected > 0, stage == .installing else { return }
        let now = min(100, Int(received * 100 / expected))
        if now != percent {
            percent = now
            changed()
        }
    }

    func showDownloadDidStartExtractingUpdate() {
        cancellation = nil
        percent = -1
        show(.installing, message: "Verifying…")
    }

    func showExtractionReceivedProgress(_ progress: Double) {}

    func showReady(toInstallAndRelaunch reply: @escaping (SPUUserUpdateChoice) -> Void) {
        wanted = false
        answer = reply
        show(.ready)
    }

    func showInstallingUpdate(
        withApplicationTerminated applicationTerminated: Bool, retryTerminatingApplication: @escaping () -> Void
    ) {}

    func showUpdateInstalledAndRelaunched(_ relaunched: Bool, acknowledgement: @escaping () -> Void) { acknowledgement() }

    func showUpdateReleaseNotes(with downloadData: SPUDownloadData) {}
    func showUpdateReleaseNotesFailedToDownloadWithError(_ error: any Error) {}
    func showUpdateInFocus() {}

    func dismissUpdateInstallation() {
        cancellation = nil
        answer = nil
    }
}

final class Updates: ExactModule {
    private var listener: Updater.Listener?

    override func call(_ request: [String: Any]) -> [String: Any] {
        let updater = Updater.shared
        if listener == nil {
            let listener = Updater.Listener { [weak self] in self?.context.changed(Updater.topic) }
            self.listener = listener
            updater.listen(listener)
        }
        switch request["update"] as? String {
        case "start": updater.start()
        // After this call has returned: Sparkle may take longer than a call may.
        case .some(let action): DispatchQueue.main.async { updater.act(action) }
        case .none: break
        }
        return updater.state
    }
}

let exactModule: ExactModule.Type = Updates.self
