//! Small typed endpoint adapters. Authentication, DPoP and refresh remain in Jacquard.
use jacquard_common::{
    bos::BosStr,
    xrpc::{EncodeError, XrpcMethod, XrpcRequest, XrpcResp},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Serialize, Deserialize)]
pub struct ProviderError {
    error: String,
    #[serde(default)]
    message: String,
}
impl std::fmt::Display for ProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Bluesky rejected the request ({})", self.error)
    }
}
impl std::error::Error for ProviderError {}

macro_rules! endpoint {
    ($request:ident, $response:ident, $nsid:literal, $method:expr) => {
        #[derive(Serialize)]
        #[serde(transparent)]
        pub struct $request(pub Value);
        pub struct $response;
        impl XrpcRequest for $request {
            const NSID: &'static str = $nsid;
            const METHOD: XrpcMethod = $method;
            type Response = $response;
        }
        impl XrpcResp for $response {
            const NSID: &'static str = $nsid;
            const ENCODING: &'static str = "application/json";
            type Output<S: BosStr> = Value;
            type Err = ProviderError;
        }
    };
}
endpoint!(
    CreateRecord,
    CreateRecordResponse,
    "com.atproto.repo.createRecord",
    XrpcMethod::Procedure("application/json")
);
endpoint!(
    PutRecord,
    PutRecordResponse,
    "com.atproto.repo.putRecord",
    XrpcMethod::Procedure("application/json")
);
endpoint!(
    GetRecord,
    GetRecordResponse,
    "com.atproto.repo.getRecord",
    XrpcMethod::Query
);

endpoint!(
    DeleteRecord,
    DeleteRecordResponse,
    "com.atproto.repo.deleteRecord",
    XrpcMethod::Procedure("application/json")
);

#[derive(Serialize)]
pub struct UploadBlob(#[serde(skip)] pub Vec<u8>);
pub struct UploadBlobResponse;
impl XrpcRequest for UploadBlob {
    const NSID: &'static str = "com.atproto.repo.uploadBlob";
    const METHOD: XrpcMethod = XrpcMethod::Procedure("application/octet-stream");
    type Response = UploadBlobResponse;
    fn encode_body(&self, buffer: &mut Vec<u8>) -> Result<(), EncodeError> {
        buffer.extend_from_slice(&self.0);
        Ok(())
    }
}
impl XrpcResp for UploadBlobResponse {
    const NSID: &'static str = "com.atproto.repo.uploadBlob";
    const ENCODING: &'static str = "application/json";
    type Output<S: BosStr> = Value;
    type Err = ProviderError;
}
