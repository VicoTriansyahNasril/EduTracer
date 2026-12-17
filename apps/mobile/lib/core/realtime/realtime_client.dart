import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:equatable/equatable.dart';
import 'package:web_socket_channel/io.dart';
import 'package:web_socket_channel/web_socket_channel.dart';

/// One frame of `GET /v1/ws`: `{type, school_id, user_id, data}`.
class RealtimeEvent extends Equatable {
  const RealtimeEvent(this.type, this.schoolId, this.data);

  static RealtimeEvent? tryParse(Object? frame) {
    if (frame is! String) return null;
    try {
      final json = jsonDecode(frame);
      if (json is! Map<String, Object?>) return null;
      final type = json['type'];
      final school = json['school_id'];
      if (type is! String || school is! String) return null;
      return RealtimeEvent(
        type,
        school,
        json['data'] as Map<String, Object?>? ?? const {},
      );
    } on FormatException {
      return null;
    }
  }

  static const attendanceRecorded = 'attendance.recorded';
  static const notificationCreated = 'notification.created';

  final String type;
  final String schoolId;
  final Map<String, Object?> data;

  @override
  List<Object?> get props => [type, schoolId, data];
}

/// Opens a WebSocket to [uri] with a bearer token.
typedef SocketConnector = WebSocketChannel Function(
  Uri uri,
  Map<String, String> headers,
);

WebSocketChannel _ioConnector(Uri uri, Map<String, String> headers) =>
    IOWebSocketChannel.connect(
      uri,
      headers: headers,
      pingInterval: const Duration(seconds: 25),
    );

/// Keeps a WebSocket to the API open while signed in and exposes its events.
///
/// Reconnects with exponential backoff (1 s … 30 s). The access token is read
/// on every (re)connect so refreshed tokens are used. Events are best effort:
/// screens reload their data when they open.
class RealtimeClient {
  RealtimeClient({
    required this.uri,
    required this.accessToken,
    this.connect = _ioConnector,
  });

  /// `ws(s)://host/v1/ws` for an API base URL.
  static Uri wsUri(String apiBaseUrl) {
    final base = Uri.parse(apiBaseUrl);
    return base.replace(
      scheme: base.scheme == 'https' ? 'wss' : 'ws',
      path: '/v1/ws',
    );
  }

  final Uri uri;

  /// Read on every (re)connect.
  final Future<String?> Function() accessToken;
  final SocketConnector connect;
  final _events = StreamController<RealtimeEvent>.broadcast();

  WebSocketChannel? _channel;
  StreamSubscription<Object?>? _sub;
  Timer? _retry;
  Duration _backoff = const Duration(seconds: 1);
  bool _running = false;

  Stream<RealtimeEvent> get events => _events.stream;

  bool get isRunning => _running;

  /// Starts (or restarts, e.g. after switching school) the connection.
  Future<void> start() async {
    await stop();
    _running = true;
    _backoff = const Duration(seconds: 1);
    await _open();
  }

  Future<void> stop() async {
    _running = false;
    _retry?.cancel();
    _retry = null;
    await _sub?.cancel();
    _sub = null;
    await _channel?.sink.close();
    _channel = null;
  }

  Future<void> dispose() async {
    await stop();
    await _events.close();
  }

  Future<void> _open() async {
    if (!_running) return;
    final token = await accessToken();
    if (token == null || !_running) return;
    try {
      final channel = connect(uri, {
        HttpHeaders.authorizationHeader: 'Bearer $token',
      });
      _channel = channel;
      await channel.ready;
      _backoff = const Duration(seconds: 1);
      _sub = channel.stream.listen(
        (frame) {
          final event = RealtimeEvent.tryParse(frame);
          if (event != null) _events.add(event);
        },
        onDone: _scheduleRetry,
        onError: (Object _) => _scheduleRetry(),
        cancelOnError: true,
      );
    } on Object {
      _scheduleRetry();
    }
  }

  void _scheduleRetry() {
    if (!_running || (_retry?.isActive ?? false)) return;
    final wait = _backoff;
    _backoff = _backoff * 2 > const Duration(seconds: 30)
        ? const Duration(seconds: 30)
        : _backoff * 2;
    _retry = Timer(wait, _open);
  }
}
