import SwiftUI

struct AuthScreen: View {
    let auth: AuthSnapshot
    let onEvent: (HostEvent) -> Void

    @State private var useAppPassword = false
    @State private var handle = ""
    @State private var appPassword = ""
    @State private var pdsOverride = ""
    @State private var appViewUrl = "https://api.colibri.social"
    @State private var showAdvanced = false

    private var signingInStage: String? {
        if case let .signingIn(stage) = auth.status { return stage }
        return nil
    }
    
    private var isProbablyActualPassword: Bool {
        return true
    }

    var body: some View {
        ZStack {
            ColaTheme.canvas(isDark: true).ignoresSafeArea()

            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("Cola")
                            .font(.cola(size: 34, weight: .heavy))
                            .foregroundStyle(.primary)
                        Text("Sign in with your Atmosphere account.")
                            .font(.cola(.subheadline))
                            .foregroundStyle(.secondary)
                    }
                    .padding(.top, 36)

                VStack(alignment: .leading, spacing: 14) {
                    Picker("Sign-in method", selection: $useAppPassword) {
                        Text("OAuth").tag(false)
                        Text("App Password").tag(true)
                    }
                    .pickerStyle(.segmented)

                    TextField("alice.bsky.social", text: $handle)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .keyboardType(.URL)
                        .padding(12)
                        .background(
                            ColaTheme.canvas(isDark: true),
                            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .strokeBorder(ColaTheme.hairline(isDark: true), lineWidth: 1)
                        )

                    if useAppPassword {
                        VStack{
                            SecureField("xxxx-xxxx-xxxx-xxxx", text: $appPassword)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .padding(12)
                                .background(
                                    ColaTheme.canvas(isDark: true),
                                    in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                                )
                                .overlay(
                                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                                        .strokeBorder(ColaTheme.hairline(isDark: true), lineWidth: 1)
                                )
                            if isProbablyActualPassword {
                                Text("Please use an App Password")                            .font(.cola(.caption2))
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }

                    DisclosureGroup("Server settings", isExpanded: $showAdvanced) {
                        VStack(spacing: 10) {
                            TextField("AppView URL", text: $appViewUrl)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .padding(10)
                                .background(
                                    ColaTheme.canvas(isDark: true),
                                    in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                                )
                                .overlay(
                                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                                        .strokeBorder(ColaTheme.hairline(isDark: true), lineWidth: 1)
                                )
                            if useAppPassword {
                                TextField("PDS override (optional)", text: $pdsOverride)
                                    .textInputAutocapitalization(.never)
                                    .autocorrectionDisabled()
                                    .padding(10)
                                    .background(
                                        ColaTheme.canvas(isDark: true),
                                        in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                                    )
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                                            .strokeBorder(ColaTheme.hairline(isDark: true), lineWidth: 1)
                                    )
                            }
                        }
                        .padding(.top, 8)
                    }
                    .font(.cola(.subheadline))
                    .foregroundStyle(.secondary)

                    if let error = auth.error {
                        Text(error)
                            .font(.cola(.caption))
                            .foregroundStyle(.red)
                    }

                    Button {
                        if useAppPassword {
                            onEvent(.loginWithAppPassword(
                                identifier: handle,
                                appPassword: appPassword,
                                pdsUrl: pdsOverride.isEmpty ? nil : pdsOverride,
                                appviewUrl: appViewUrl
                            ))
                        } else {
                            onEvent(.startOAuthLogin(handle: handle, appviewUrl: appViewUrl))
                        }
                    } label: {
                        HStack(spacing: 8) {
                            if let stage = signingInStage {
                                ProgressView().tint(.white)
                                Text(stage)
                                    .font(.cola(.body, weight: .semibold))
                            } else {
                                Text(useAppPassword ? "Sign in" : "Continue")
                                    .font(.cola(.body, weight: .semibold))
                            }
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 4)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(ColaTheme.accent)
                    .disabled(signingInStage != nil || handle.trimmingCharacters(in: .whitespaces).isEmpty)
                    
                    if !useAppPassword {
                        Text("You will be redirected to your Account Service to sign in.")
                            .font(.cola(.caption2))
                            .foregroundStyle(.secondary)
                    }
                }
                .padding(18)
                .background(
                    ColaTheme.surface(isDark: true),
                    in: RoundedRectangle(cornerRadius: 14, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .strokeBorder(ColaTheme.hairline(isDark: true), lineWidth: 1)
                )

                // only in debug mode
//                
//                Button("Try Demo") {
//                    onEvent(.enterDemoMode)
//                }
//                .font(.cola(.subheadline, weight: .medium))
//                .foregroundStyle(.secondary)
//                .frame(maxWidth: .infinity)
//                .padding(.vertical, 10)
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
            }
        }
        .preferredColorScheme(.dark)
        .onAppear { appViewUrl = auth.appviewUrl }
    }
}

#if DEBUG
#Preview("Auth — Signed Out") {
    AuthScreen(auth: ColaPreviewData.authSignedOut, onEvent: { _ in })
}

#Preview("Auth — Error") {
    AuthScreen(auth: ColaPreviewData.authError, onEvent: { _ in })
}
#endif
