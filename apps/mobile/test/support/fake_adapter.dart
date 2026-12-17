import 'dart:convert';
import 'dart:typed_data';

import 'package:dio/dio.dart';

/// A recorded request seen by [FakeAdapter].
class SeenRequest {
  SeenRequest(this.method, this.path, this.headers, this.body);

  final String method;
  final String path;
  final Map<String, dynamic> headers;
  final Object? body;
}

typedef FakeResponder = Future<FakeResponse> Function(RequestOptions options);

class FakeResponse {
  const FakeResponse(this.status, [this.body, this.contentType]);

  final int status;
  final Object? body;
  final String? contentType;
}

/// In-memory HTTP adapter: every request goes to [responder].
class FakeAdapter implements HttpClientAdapter {
  FakeAdapter(this.responder);

  final FakeResponder responder;
  final List<SeenRequest> seen = [];

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<Uint8List>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    seen.add(
      SeenRequest(
        options.method,
        options.path,
        Map.of(options.headers),
        options.data,
      ),
    );
    final res = await responder(options);
    final contentType =
        res.contentType ??
        (res.status >= 400 ? 'application/problem+json' : 'application/json');
    return ResponseBody.fromString(
      res.body == null ? '' : jsonEncode(res.body),
      res.status,
      headers: {
        Headers.contentTypeHeader: [contentType],
      },
    );
  }

  @override
  void close({bool force = false}) {}
}

Map<String, Object?> problem(String slug, int status) => {
  'type': 'https://edutracer.app/problems/$slug',
  'title': 'Error',
  'status': status,
};

Map<String, Object?> tokenJson({
  String access = 'access-1',
  String refresh = 'refresh-1',
  String? activeSchoolId = 's1',
  List<String> roles = const ['teacher'],
  List<Map<String, Object?>>? memberships,
}) => {
  'access_token': access,
  'token_type': 'Bearer',
  'expires_in': 900,
  'refresh_token': refresh,
  'active_school_id': activeSchoolId,
  'roles': roles,
  'memberships':
      memberships ??
      [
        {
          'school_id': 's1',
          'school_name': 'SMA Satu',
          'roles': ['teacher'],
        },
      ],
};

Map<String, Object?> meJson({
  String? activeSchoolId = 's1',
  List<String> roles = const ['teacher'],
  List<Map<String, Object?>>? memberships,
}) => {
  'id': 'u1',
  'name': 'Rina',
  'email': 'rina@example.com',
  'phone': null,
  'active_school_id': activeSchoolId,
  'roles': roles,
  'memberships':
      memberships ??
      [
        {
          'school_id': 's1',
          'school_name': 'SMA Satu',
          'roles': ['teacher'],
        },
      ],
};
