import { create, fromBinary, toBinary, type MessageInitShape } from "@bufbuild/protobuf";
import { GetProgramGuideRequestSchema, GetProgramGuideResponseSchema } from "../src/index";

export function guideRequest(body: Uint8Array) {
  return fromBinary(GetProgramGuideRequestSchema, body);
}

export function guideResponse(data: MessageInitShape<typeof GetProgramGuideResponseSchema>) {
  return Buffer.from(toBinary(GetProgramGuideResponseSchema, create(GetProgramGuideResponseSchema, data)));
}
