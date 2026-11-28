//! A Gateway with one online model on a fake provider, for the security
//! tests that need a reply from a provider (S-3.12, S-3.20).

use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};

/// A Gateway with one online model, `fake/chat`, on the connection
/// `fake` at a fake provider set up by `config`; the provider is
/// stopped by [`finish_with_provider`].
pub(super) fn start_with_provider(
    test: &str,
    config: &gateway_fakes::provider::ProviderConfig,
) -> (
    TestHome,
    RunningGateway,
    Discovery,
    gateway_fakes::FakeServer,
) {
    let home = TestHome::new(test).unwrap();
    let root = home.root().join("provider");
    std::fs::create_dir_all(&root).unwrap();
    gateway_fakes::provider::write_config(&root, config).unwrap();
    let exe = gateway_conformance::fake_exe("fake-provider").unwrap();
    let provider = gateway_fakes::FakeServer::start(&exe, &root).unwrap();
    let settings = gateway_conformance::discovery::settings_path(&home);
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"gateway-key\"\n\n\
             [hf]\nbase_url = \"{}\"\n\n\
             [[endpoint]]\nid = \"fake\"\nbase_url = \"{}/v1/\"\napi_key = \"sk-provider-secret\"\n\n\
             [[model]]\nname = \"fake/chat\"\nupstream = \"real-model-1\"\ncontext = 1000\n\
             endpoints = [\"fake\"]\n\n[[profile]]\nname = \"default\"\nmodels = []\n",
            gateway_conformance::NO_HF,
            provider.url()
        ),
    )
    .unwrap();
    gateway_conformance::select_profile(&settings, "default").unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    (home, gateway, found, provider)
}

/// Stops what [`start_with_provider`] started and removes the home.
pub(super) fn finish_with_provider(
    home: TestHome,
    gateway: RunningGateway,
    provider: gateway_fakes::FakeServer,
) {
    gateway.kill().unwrap();
    provider.stop().unwrap();
    home.remove().unwrap();
}
