use super::types::UpdateManifest;
use crate::services::llm_service::SuggestedParams;
use std::sync::mpsc;

pub struct ExternalServices {
    pub llm_result_rx: Option<mpsc::Receiver<Result<SuggestedParams, String>>>,
    pub update_result_rx: Option<mpsc::Receiver<Result<UpdateManifest, String>>>,
}

impl ExternalServices {
    pub fn new() -> Self {
        Self {
            llm_result_rx: None,
            update_result_rx: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_llm_rx_none_by_default() {
        let es = ExternalServices::new();
        assert!(es.llm_result_rx.is_none());
    }

    #[test]
    fn test_llm_result_rx_can_be_set() {
        let mut es = ExternalServices::new();
        let (tx, rx) = std::sync::mpsc::channel();
        es.llm_result_rx = Some(rx);
        assert!(es.llm_result_rx.is_some());

        // Send a result through the channel
        tx.send(Ok(crate::services::llm_service::SuggestedParams {
            kp: 1.0,
            ki: 0.1,
            kd: 0.01,
            reasoning: "test".into(),
        }))
        .unwrap();

        let received = es.llm_result_rx.as_ref().unwrap().try_recv();
        assert!(received.is_ok());
        let result = received.unwrap();
        assert!(result.is_ok());
        assert_eq!(result.unwrap().kp, 1.0);
    }

    #[test]
    fn test_llm_result_rx_error_path() {
        let mut es = ExternalServices::new();
        let (tx, rx) = std::sync::mpsc::channel();
        es.llm_result_rx = Some(rx);

        tx.send(Err("LLM timeout".into())).unwrap();

        let received = es.llm_result_rx.as_ref().unwrap().try_recv();
        assert!(received.is_ok());
        let result = received.unwrap();
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "LLM timeout");
    }
}
