import { create, fromBinary, toBinary, type MessageInitShape } from "@bufbuild/protobuf";
import { ListReservationsRequestSchema, ListReservationsResponseSchema } from "../src/index";

export function reservationRequest(body: Uint8Array) {
  return fromBinary(ListReservationsRequestSchema, body);
}

export function reservationResponse(data: MessageInitShape<typeof ListReservationsResponseSchema>) {
  return Buffer.from(toBinary(ListReservationsResponseSchema, create(ListReservationsResponseSchema, data)));
}
