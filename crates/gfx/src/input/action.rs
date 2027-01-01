#[derive(Clone, Debug)]
pub enum PageAction {
    Navigate(String),
    ActivateControl(html::internal::Id),
}
