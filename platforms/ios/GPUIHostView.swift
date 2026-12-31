import SwiftUI
import UIKit

/// Embeds the GPUI CAMetalLayer-backed UIViewController inside SwiftUI.
///
/// Uses synchronous CATransaction frame updates + ProMotion CADisplayLink paused
/// automatically via `gpui_ios_set_frame_waker` when GPUI has no pending frame demand.
struct GPUIHostView: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> GPUIContainerViewController {
        GPUIContainerViewController()
    }

    func updateUIViewController(_ uiViewController: GPUIContainerViewController, context: Context) {}
}

final class GPUIContainerViewController: UIViewController, UIGestureRecognizerDelegate {
    private let gpuiWindow: UnsafeMutableRawPointer
    private let gpuiController: UIViewController
    private var displayLink: CADisplayLink?
    private var didDismissKeyboardInPan = false

    init() {
        cola_ios_start_embedded()
        guard let window = gpui_ios_get_window(),
              let controllerPtr = gpui_ios_view_controller(window) else {
            fatalError("Could not initialize embedded GPUI Metal window")
        }
        self.gpuiWindow = window
        self.gpuiController = Unmanaged<UIViewController>.fromOpaque(controllerPtr).takeUnretainedValue()
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is unsupported")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        addChild(gpuiController)
        gpuiController.view.frame = view.bounds
        view.addSubview(gpuiController.view)
        gpuiController.didMove(toParent: self)

        let pan = UIPanGestureRecognizer(target: self, action: #selector(handleFeedPan(_:)))
        pan.cancelsTouchesInView = false
        pan.delaysTouchesBegan = false
        pan.delaysTouchesEnded = false
        pan.delegate = self
        view.addGestureRecognizer(pan)

        let touchTracker = UILongPressGestureRecognizer(target: self, action: #selector(handleTouchState(_:)))
        touchTracker.minimumPressDuration = 0
        touchTracker.allowableMovement = .greatestFiniteMagnitude
        touchTracker.cancelsTouchesInView = false
        touchTracker.delaysTouchesBegan = false
        touchTracker.delaysTouchesEnded = false
        touchTracker.delegate = self
        view.addGestureRecognizer(touchTracker)
    }

    deinit {
        NotificationCenter.default.removeObserver(
            self,
            name: .NSProcessInfoPowerStateDidChange,
            object: nil
        )
        gpui_ios_set_frame_waker(gpuiWindow, nil, nil)
        displayLink?.invalidate()
        displayLink = nil
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        guard view.bounds.width > 0, view.bounds.height > 0,
              gpuiController.view.frame != view.bounds else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        gpuiController.view.frame = view.bounds
        gpui_ios_layout_view(gpuiWindow)
        _ = gpui_ios_request_frame(gpuiWindow)
        CATransaction.commit()
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        let link = CADisplayLink(target: self, selector: #selector(renderFrame))
        displayLink = link
        applyPreferredFrameRate()
        link.add(to: .main, forMode: .common)

        let rawSelf = Unmanaged.passUnretained(self).toOpaque()
        gpui_ios_set_frame_waker(gpuiWindow, { ctx in
            guard let ctx else { return }
            let controller = Unmanaged<GPUIContainerViewController>.fromOpaque(ctx).takeUnretainedValue()
            controller.resumeDisplayLink()
        }, rawSelf)

        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handlePowerStateChange),
            name: .NSProcessInfoPowerStateDidChange,
            object: nil
        )
    }

    override func viewWillDisappear(_ animated: Bool) {
        NotificationCenter.default.removeObserver(
            self,
            name: .NSProcessInfoPowerStateDidChange,
            object: nil
        )
        gpui_ios_set_frame_waker(gpuiWindow, nil, nil)
        displayLink?.invalidate()
        displayLink = nil
        super.viewWillDisappear(animated)
    }

    @objc private func handlePowerStateChange() {
        applyPreferredFrameRate()
    }

    private func applyPreferredFrameRate() {
        guard let link = displayLink else { return }
        if ProcessInfo.processInfo.isLowPowerModeEnabled {
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60)
        } else {
            let maxFPS = Float(view.window?.windowScene?.screen.maximumFramesPerSecond ?? 120)
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: maxFPS, preferred: maxFPS)
        }
    }

    fileprivate func resumeDisplayLink() {
        if Thread.isMainThread {
            displayLink?.isPaused = false
        } else {
            DispatchQueue.main.async { [weak self] in
                self?.displayLink?.isPaused = false
            }
        }
    }

    @objc private func renderFrame() {
        let wantsMore = gpui_ios_request_frame(gpuiWindow)
        if !wantsMore {
            displayLink?.isPaused = true
        }
    }

    @objc private func handleTouchState(_ gesture: UILongPressGestureRecognizer) {
        switch gesture.state {
        case .began:
            cola_ios_set_feed_touch_down(true)
        case .ended, .cancelled, .failed:
            cola_ios_set_feed_touch_down(false)
            resumeDisplayLink()
        default:
            break
        }
    }

    @objc private func handleFeedPan(_ pan: UIPanGestureRecognizer) {
        switch pan.state {
        case .began:
            didDismissKeyboardInPan = false
        case .changed:
            guard !didDismissKeyboardInPan else { return }
            let t = pan.translation(in: view)
            let v = pan.velocity(in: view)
            if (t.y > 24 || (t.y > 10 && v.y > 220)) && t.y > abs(t.x) * 1.25 {
                didDismissKeyboardInPan = true
                UIApplication.shared.sendAction(
                    #selector(UIResponder.resignFirstResponder),
                    to: nil,
                    from: nil,
                    for: nil
                )
            }
        case .ended, .cancelled, .failed:
            didDismissKeyboardInPan = false
        default:
            break
        }
    }

    func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        if let pan = gestureRecognizer as? UIPanGestureRecognizer {
            let v = pan.velocity(in: view)
            return v.y > 0 && v.y > abs(v.x) * 1.1
        }
        return true
    }

    func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer,
        shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer
    ) -> Bool {
        otherGestureRecognizer.view?.isDescendant(of: view) == true
    }
}
