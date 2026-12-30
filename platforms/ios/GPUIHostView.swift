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

final class GPUIContainerViewController: UIViewController {
    private let gpuiWindow: UnsafeMutableRawPointer
    private let gpuiController: UIViewController
    private var displayLink: CADisplayLink?

    init() {
        colibri_ios_start_embedded()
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

        let rawSelf = Unmanaged.passUnretained(self).toOpaque()
        gpui_ios_set_frame_waker(gpuiWindow, { ctx in
            guard let ctx else { return }
            let controller = Unmanaged<GPUIContainerViewController>.fromOpaque(ctx).takeUnretainedValue()
            controller.resumeDisplayLink()
        }, rawSelf)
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
        let maxFPS = Float(view.window?.windowScene?.screen.maximumFramesPerSecond ?? 120)
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: maxFPS, preferred: maxFPS)
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    override func viewWillDisappear(_ animated: Bool) {
        gpui_ios_set_frame_waker(gpuiWindow, nil, nil)
        displayLink?.invalidate()
        displayLink = nil
        super.viewWillDisappear(animated)
    }

    fileprivate func resumeDisplayLink() {
        displayLink?.isPaused = false
    }

    @objc private func renderFrame() {
        let wantsMore = gpui_ios_request_frame(gpuiWindow)
        if !wantsMore {
            displayLink?.isPaused = true
        }
    }
}
