// SPDX-License-Identifier: GPL-2.0-or-later
//! The services with what reaches outside the process replaced, for the tests
//! of a user interface: the key store, the sign-in and Drive are the test's,
//! the machine has a fixed id and every Hub request is refused, unless the
//! test gives a Hub of its own.

use std::sync::Arc;

use pipette_drive::DriveApi;
use pipette_entry_store::RandomUuid;
use pipette_google_auth::AuthConfig;
use pipette_hub::{HubDestination, HubRequesters, IdTokenSource};
use pipette_net::{HttpError, HttpRequest, HttpRequester};
use pipette_secret_store::Keystore;
use pipette_typing_analytics::MachineIdentity;

use crate::owner::OtherDirectory;
use crate::{Backends, Services, ServicesDeps, hub};

/// What a test gives in place of this machine and the network. The clones a
/// test keeps let it build the services again, as a next launch does.
pub struct Fakes {
    pub keystore: Arc<dyn Keystore>,
    pub auth: AuthConfig,
    pub drive: Arc<dyn DriveApi>,
}

/// A Hub in the test's memory: what takes the requests, and the id_token the
/// Hub's sign-in is made with.
pub struct FakeHubAccess {
    pub requester: Arc<dyn HttpRequester>,
    pub id_tokens: Arc<dyn IdTokenSource>,
}

/// The address a Hub of the test is asked at; nothing is sent to it.
const FAKE_HUB_URL: &str = "http://127.0.0.1:9";

impl Services {
    /// [`Services::new`] on `fakes`.
    pub fn with_fakes(deps: ServicesDeps, fakes: Fakes) -> Result<Self, OtherDirectory> {
        let refusing: Arc<dyn HttpRequester> =
            Arc::new(|_: HttpRequest| Err(HttpError::Refused("a test".to_owned())));
        let id_tokens: Arc<dyn IdTokenSource> = Arc::new(|| None);
        Self::with_fake_hub(deps, fakes, FakeHubAccess { requester: refusing, id_tokens })
    }

    /// [`Services::with_fakes`] with every Hub request going to `hub`.
    pub fn with_fake_hub(
        deps: ServicesDeps,
        fakes: Fakes,
        hub: FakeHubAccess,
    ) -> Result<Self, OtherDirectory> {
        if deps.lock.user_data() != deps.user_data {
            return Err(OtherDirectory {
                locked: deps.lock.user_data().to_path_buf(),
                user_data: deps.user_data,
            });
        }
        let Fakes { keystore, auth, drive } = fakes;
        let identity =
            MachineIdentity::new(&deps.user_data, Arc::new(RandomUuid), Box::new(|| Ok("machine".into())));
        let FakeHubAccess { requester, id_tokens } = hub;
        let backends = Backends {
            keystore,
            auth,
            drive: Box::new(move |_| drive),
            identity,
            hub: Box::new(move |auth| {
                let url = |name: &str| (name == "PIPETTE_HUB_URL").then(|| FAKE_HUB_URL.to_owned());
                let destination = HubDestination::resolve(true, &url);
                hub::build(destination, HubRequesters::single(requester), id_tokens, Some(auth))
            }),
        };
        Ok(Self::assemble(deps, backends))
    }
}
