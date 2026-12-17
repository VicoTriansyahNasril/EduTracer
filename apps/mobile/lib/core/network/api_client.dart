import 'package:dio/dio.dart';

/// Dio instances configured for the EduTracer API.
///
/// [dio] carries the auth interceptor and is what feature code uses;
/// [plain] has no interceptors and is used for `/v1/auth/*` and for
/// retrying requests after a token refresh.
class ApiClient {
  ApiClient({required String baseUrl})
    : this.withDio(
        Dio(
          BaseOptions(
            baseUrl: baseUrl,
            connectTimeout: const Duration(seconds: 5),
            receiveTimeout: const Duration(seconds: 15),
            headers: {'Accept': 'application/json'},
          ),
        ),
      );

  ApiClient.withDio(this.dio) : plain = Dio(dio.options) {
    plain.httpClientAdapter = dio.httpClientAdapter;
  }

  final Dio dio;
  final Dio plain;
}
