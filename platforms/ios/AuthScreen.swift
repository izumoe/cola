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

    var body: some View {
        ScrollView {
            VStack(spacing: 18) {
                RoundedRectangle(cornerRadius: 20, style: .continuous)
                    .fill(Color(red: 0.345, green: 0.396, blue: 0.949))
                    .frame(width: 64, height: 64)
                    .overlay(Text("C").font(.colibri(.largeTitle, weight: .bold)).foregroundStyle(.white))
                    .padding(.top, 36)

                VStack(spacing: 4) {
                    Text("Welcome back!").font(.colibri(.title2, weight: .bold))
                    Text("Sign in to Colibri with your AT Protocol account")
                        .font(.colibri(.subheadline))
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                }

                VStack(alignment: .leading, spacing: 12) {
                    Picker("Sign-in method", selection: $useAppPassword) {
                        Text("ATProto OAuth").tag(false)
                        Text("App Password").tag(true)
                    }
                    .pickerStyle(.segmented)

                    TextField("alice.bsky.social", text: $handle)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .keyboardType(.URL)
                        .padding(12)
                        .background(.quaternary.opacity(0.45), in: RoundedRectangle(cornerRadius: 12))

                    if useAppPassword {
                        SecureField("xxxx-xxxx-xxxx-xxxx", text: $appPassword)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .padding(12)
                            .background(.quaternary.opacity(0.45), in: RoundedRectangle(cornerRadius: 12))
                    }

                    DisclosureGroup("Server & AppView settings", isExpanded: $showAdvanced) {
                        VStack(spacing: 10) {
                            TextField("Colibri AppView URL", text: $appViewUrl)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .padding(10)
                                .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 10))
                            if useAppPassword {
                                TextField("PDS override (optional)", text: $pdsOverride)
                                    .textInputAutocapitalization(.never)
                                    .autocorrectionDisabled()
                                    .padding(10)
                                    .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 10))
                            }
                        }
                        .padding(.top, 6)
                    }
                    .font(.colibri(.caption))

                    if let error = auth.error {
                        Text(error)
                            .font(.colibri(.caption))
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
                        HStack {
                            if let stage = signingInStage {
                                ProgressView().tint(.white)
                                Text(stage)
                            } else {
                                Text(useAppPassword ? "Sign in with App Password" : "Continue with ATProto")
                                    .font(.colibri(.body, weight: .semibold))
                            }
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 12)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(Color(red: 0.345, green: 0.396, blue: 0.949))
                    .disabled(signingInStage != nil || handle.trimmingCharacters(in: .whitespaces).isEmpty)
                }
                .padding(18)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20))

                Button("Explore Demo Space") {
                    onEvent(.enterDemoMode)
                }
                .buttonStyle(.bordered)
                .frame(maxWidth: .infinity)
            }
            .padding(20)
        }
        .preferredColorScheme(.dark)
        .onAppear { appViewUrl = auth.appviewUrl }
    }
}
