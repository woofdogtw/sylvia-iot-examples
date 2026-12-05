use std::{
    collections::{HashMap, VecDeque},
    error::Error as StdError,
    io::{Error as IoError, ErrorKind},
    sync::{Arc, Mutex},
};

use axum::Router;
use sylvia_iot_sdk::{
    mq::{Connection, Format, Options as MgrOptions, application::ApplicationMgr},
    util::client_config,
};
use url::Url;

use crate::libs::{
    DlData, UlData,
    config::{self, Config},
    data_handler::MgrHandler,
};

mod v1;

/// The resources used by this service.
#[derive(Clone)]
pub struct State {
    /// The scope root path for the service.
    ///
    /// For example `app-demo`, the APIs are
    /// - `http://host:port/app-demo/api/v1/data/xxx`
    pub scope_path: &'static str,
    pub mq_conns: Arc<Mutex<HashMap<String, Connection>>>,
    pub mgr: Arc<Mutex<ApplicationMgr>>,
    pub latest_uldata: Arc<Mutex<VecDeque<UlData>>>,
    pub latest_dldata: Arc<Mutex<VecDeque<DlData>>>,
}

/// To create resources for the service.
pub async fn new_state(
    scope_path: &'static str,
    conf: &Config,
    client_conf: &client_config::Config,
) -> Result<State, Box<dyn StdError>> {
    let conf = config::apply_default(conf);
    let host_uri = match Url::parse(conf.mq_uri.as_ref().unwrap()) {
        Err(e) => return Err(Box::new(IoError::new(ErrorKind::InvalidInput, e))),
        Ok(uri) => uri,
    };
    let format = match Format::from_name(conf.format.as_ref().unwrap()) {
        None => {
            let e = format!("invalid format: {}", conf.format.as_ref().unwrap());
            return Err(Box::new(IoError::new(ErrorKind::InvalidInput, e)));
        }
        Some(format) => format,
    };
    let tls_config = match client_config::tls_config(client_conf) {
        Err(e) => return Err(Box::new(IoError::new(ErrorKind::InvalidInput, e))),
        Ok(tls_config) => tls_config,
    };

    let mq_conns = Arc::new(Mutex::new(HashMap::new()));
    let latest_uldata = Arc::new(Mutex::new(VecDeque::new()));
    let latest_dldata = Arc::new(Mutex::new(VecDeque::new()));
    let handler = Arc::new(MgrHandler::new(
        latest_uldata.clone(),
        latest_dldata.clone(),
    ));
    let unit = conf.unit.as_ref().unwrap();
    let code = conf.code.as_ref().unwrap();
    let opts = MgrOptions::new(unit, unit, code, code)
        .format(format)
        .tls_config(tls_config);
    let mgr = match ApplicationMgr::new(mq_conns.clone(), &host_uri, opts, handler) {
        Err(e) => return Err(Box::new(IoError::new(ErrorKind::InvalidInput, e))),
        Ok(mgr) => Arc::new(Mutex::new(mgr)),
    };

    Ok(State {
        scope_path,
        mq_conns,
        mgr,
        latest_uldata,
        latest_dldata,
    })
}

/// To register service URIs in the specified root path.
pub fn new_service(state: &State) -> Router {
    Router::new().nest(
        state.scope_path,
        Router::new().merge(v1::data::new_service("/api/v1/data", state)),
    )
}
