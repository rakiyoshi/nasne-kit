import { create, fromBinary, toBinary, type MessageInitShape } from "@bufbuild/protobuf";
import { ListDevicesResponseSchema, ListRecordingsRequestSchema, ListRecordingsResponseSchema, CreateReservationRequestSchema, CancelReservationRequestSchema, GetStorageInfoResponseSchema } from "../src/index";

export function withoutDevice(body: Uint8Array, id: string) {
  const result = fromBinary(ListDevicesResponseSchema, body);
  result.devices = result.devices.filter(device => device.id !== id);
  return Buffer.from(toBinary(ListDevicesResponseSchema, result));
}

export const recordingsRequest = (body: Uint8Array) => fromBinary(ListRecordingsRequestSchema, body);
export const createReservationRequest = (body: Uint8Array) => fromBinary(CreateReservationRequestSchema, body);
export const cancelReservationRequest = (body: Uint8Array) => fromBinary(CancelReservationRequestSchema, body);
export const recordingsResponse = (data: MessageInitShape<typeof ListRecordingsResponseSchema>) =>
  Buffer.from(toBinary(ListRecordingsResponseSchema, create(ListRecordingsResponseSchema, data)));

export const storageInfoResponse = (data: MessageInitShape<typeof GetStorageInfoResponseSchema>) =>
  Buffer.from(toBinary(GetStorageInfoResponseSchema, create(GetStorageInfoResponseSchema, data)));

export const devicesResponse = (data: MessageInitShape<typeof ListDevicesResponseSchema>) =>
  Buffer.from(toBinary(ListDevicesResponseSchema, create(ListDevicesResponseSchema, data)));
