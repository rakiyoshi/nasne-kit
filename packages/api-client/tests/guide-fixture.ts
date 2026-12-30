import { create, fromBinary, toBinary, type MessageInitShape } from "@bufbuild/protobuf";
import { GetProgramGuideRequestSchema, GetProgramGuideResponseSchema, SearchProgramsRequestSchema, SearchProgramsResponseSchema } from "../src/index";

export function guideRequest(body: Uint8Array) {
  return fromBinary(GetProgramGuideRequestSchema, body);
}

export function guideResponse(data: MessageInitShape<typeof GetProgramGuideResponseSchema>) {
  return Buffer.from(toBinary(GetProgramGuideResponseSchema, create(GetProgramGuideResponseSchema, data)));
}

export function searchRequest(body: Uint8Array) {
  return fromBinary(SearchProgramsRequestSchema, body);
}

export function searchResponse(data: MessageInitShape<typeof SearchProgramsResponseSchema>) {
  return Buffer.from(toBinary(SearchProgramsResponseSchema, create(SearchProgramsResponseSchema, data)));
}
