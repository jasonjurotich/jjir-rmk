//! The USB driver of Embassy, and it tells `keys::host` what the computer asks:
//! that shows which system it runs.

use embassy_usb::driver::{
  Bus, Driver, EndpointAddress, EndpointAllocError, EndpointConfig,
  EndpointDisabledError, EndpointError, Event, Speed, Unsupported,
};
use keys::host;

pub struct Listening<D>(pub D);
pub struct ListeningBus<B>(B);

impl<'a, D: Driver<'a>> Driver<'a> for Listening<D> {
  type EndpointOut = D::EndpointOut;
  type EndpointIn = D::EndpointIn;
  type Bus = ListeningBus<D::Bus>;

  fn max_speed(&self) -> Speed {
    self.0.max_speed()
  }
  fn alloc_endpoint_out(
    &mut self,
    config: &EndpointConfig,
  ) -> Result<Self::EndpointOut, EndpointAllocError> {
    self.0.alloc_endpoint_out(config)
  }
  fn alloc_endpoint_in(
    &mut self,
    config: &EndpointConfig,
  ) -> Result<Self::EndpointIn, EndpointAllocError> {
    self.0.alloc_endpoint_in(config)
  }
  fn start(self, control_max_packet_size: u16) -> Self::Bus {
    ListeningBus(self.0.start(control_max_packet_size))
  }
}

impl<B: Bus> Bus for ListeningBus<B> {
  async fn poll(&mut self) -> Event {
    let event = self.0.poll().await;
    match event {
      Event::Setup(setup) => host::setup(&setup),
      Event::Reset(_) => host::reset(),
      _ => {}
    }
    event
  }

  async fn enable(&mut self) {
    self.0.enable().await
  }
  async fn disable(&mut self) {
    self.0.disable().await
  }
  fn control_max_packet_size(&self) -> usize {
    self.0.control_max_packet_size()
  }
  async fn control_data_out(
    &mut self,
    buf: &mut [u8],
  ) -> Result<usize, EndpointError> {
    self.0.control_data_out(buf).await
  }
  async fn control_data_in(
    &mut self,
    data: &[u8],
    needs_zlp: bool,
  ) -> Result<(), EndpointDisabledError> {
    self.0.control_data_in(data, needs_zlp).await
  }
  async fn control_accept(&mut self) {
    self.0.control_accept().await
  }
  async fn control_reject(&mut self) {
    self.0.control_reject().await
  }
  async fn control_accept_set_address(&mut self, addr: u8) {
    self.0.control_accept_set_address(addr).await
  }
  async fn endpoint_set_enabled(&mut self, ep: EndpointAddress, on: bool) {
    self.0.endpoint_set_enabled(ep, on).await
  }
  fn endpoint_is_enabled(&mut self, ep: EndpointAddress) -> bool {
    self.0.endpoint_is_enabled(ep)
  }
  async fn endpoint_set_stalled(&mut self, ep: EndpointAddress, on: bool) {
    self.0.endpoint_set_stalled(ep, on).await
  }
  fn endpoint_is_stalled(&mut self, ep: EndpointAddress) -> bool {
    self.0.endpoint_is_stalled(ep)
  }
  async fn force_reset(&mut self) -> Result<(), Unsupported> {
    self.0.force_reset().await
  }
  async fn remote_wakeup(&mut self) -> Result<(), Unsupported> {
    self.0.remote_wakeup().await
  }
}
