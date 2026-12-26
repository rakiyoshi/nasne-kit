import { create, fromBinary, toBinary, type MessageInitShape } from "@bufbuild/protobuf";
import { CreateReservationRequestSchema, CreateReservationResponseSchema, ReservationRecurrence, ListReservationsRequestSchema, ListReservationsResponseSchema } from "../src/index";

export function reservationRequest(body: Uint8Array) {
  return fromBinary(ListReservationsRequestSchema, body);
}

/** Drops the recurrence that an API without weekly support would ignore. */
export function withoutRecurrence(body: Uint8Array) {
  const request = fromBinary(CreateReservationRequestSchema, body);
  request.recurrence = ReservationRecurrence.UNSPECIFIED;
  return Buffer.from(toBinary(CreateReservationRequestSchema, request));
}

export function unconfirmedRecurrence(body: Uint8Array) {
  const response = fromBinary(CreateReservationResponseSchema, body);
  response.recurrence = ReservationRecurrence.UNSPECIFIED;
  return Buffer.from(toBinary(CreateReservationResponseSchema, response));
}

export function reservationResponse(data: MessageInitShape<typeof ListReservationsResponseSchema>) {
  return Buffer.from(toBinary(ListReservationsResponseSchema, create(ListReservationsResponseSchema, data)));
}
