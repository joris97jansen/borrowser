#[derive(Clone, Debug)]
pub enum PageAction {
    Navigate(String),
    ActivateButton(html::internal::Id),
}
